// NOVA native egui painter. Direct3D 11 draws raw egui triangle meshes into
// premultiplied DXGI swap chains. DirectComposition presents transparent pixels.
// All entry points run on one UI thread. No implicit HWND creation or activation.
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <dxgi1_3.h>
#include <d3d11.h>
#include <dcomp.h>
#include <d3dcompiler.h>
#include <wrl/client.h>
#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <memory>
#include <unordered_map>
#pragma comment(lib, "d3d11.lib")
#pragma comment(lib, "d3dcompiler.lib")
#pragma comment(lib, "dxgi.lib")
#pragma comment(lib, "dcomp.lib")

namespace {
using Microsoft::WRL::ComPtr;
thread_local char failure[160] = {};
struct Failed {};
void verify(HRESULT hr, int line) {
    if (FAILED(hr)) {
        std::snprintf(failure, sizeof failure, "dx.cpp:%d HRESULT 0x%08lX", line, static_cast<unsigned long>(hr));
        throw Failed{};
    }
}
#define CHECK(call) verify((call), __LINE__)
#define REQUIRE(expr) do { if (!(expr)) verify(E_INVALIDARG, __LINE__); } while (0)
void out_of_memory() { std::snprintf(failure, sizeof failure, "Direct3D allocation failed"); }

// Gamma-space multiplication and interleaved gradient noise match egui_glow.
// The rasterizer passes top-left pixel centers, whereas GLSL uses bottom-left.
constexpr char shader[] = R"hlsl(
cbuffer Screen : register(b0) { float2 points; float height; float unused; };
struct Output { float4 position:SV_POSITION; float2 uv:TEXCOORD; float4 color:COLOR; };
Output vs(float2 pos:POSITION, float2 uv:TEXCOORD, float4 color:COLOR) {
    Output o;
    o.position=float4(2.0*pos.x/points.x-1.0,1.0-2.0*pos.y/points.y,0.0,1.0);
    o.uv=uv;
    o.color=color;
    return o;
}
Texture2D image : register(t0);
SamplerState filtering : register(s0);
float4 ps(Output input):SV_Target {
    float4 color = image.Sample(filtering,input.uv) * input.color;
    float2 pixel = float2(input.position.x, height-input.position.y);
    float ramp = dot(pixel, float2(0.06711056, 0.00583715));
    float noise = frac(52.9829189*frac(ramp)) - 0.5;
    color.rgb += noise * (0.95/255.0);
    return color;
}
)hlsl";
ComPtr<ID3DBlob> compile(const char* function, const char* profile) {
    ComPtr<ID3DBlob> result, errors;
    auto hr = D3DCompile(shader, sizeof shader-1, nullptr, nullptr, nullptr, function, profile,
        D3DCOMPILE_OPTIMIZATION_LEVEL3 | D3DCOMPILE_ENABLE_STRICTNESS, 0, &result, &errors);
    if (FAILED(hr) && errors) {
        std::snprintf(failure, sizeof failure, "NOVA %s: %.130s", function,
            static_cast<const char*>(errors->GetBufferPointer()));
        throw Failed{};
    }
    CHECK(hr);
    return result;
}

struct Image {
    ComPtr<ID3D11Texture2D> texture;
    ComPtr<ID3D11ShaderResourceView> view;
    int width, height;
    bool linear;
};

struct Surface {
    ComPtr<IDCompositionTarget> target;
    ComPtr<IDCompositionVisual> visual;
    ComPtr<IDXGISwapChain1> swap;
    ComPtr<ID3D11RenderTargetView> rtv;
    UINT width = 0, height = 0;
};

// One streaming buffer per data kind, shared by every viewport. Append on
// NO_OVERWRITE until exhausted. WRITE_DISCARD allows GPU reads to finish safely.
struct Stream {
    ComPtr<ID3D11Buffer> buffer;
    UINT capacity = 0, used = 0;
    UINT upload(ID3D11Device* dev, ID3D11DeviceContext* ctx, D3D11_BIND_FLAG type,
                const void* src, UINT bytes) {
        if (capacity < bytes) {
            D3D11_BUFFER_DESC desc = {};
            desc.ByteWidth = (bytes + 65535u) & ~65535u;
            desc.Usage = D3D11_USAGE_DYNAMIC;
            desc.BindFlags = type;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_WRITE;
            ComPtr<ID3D11Buffer> next;
            CHECK(dev->CreateBuffer(&desc, nullptr, &next));
            buffer = std::move(next);
            capacity = desc.ByteWidth;
            used = 0;
        }
        if (capacity-used < bytes) used = 0;
        UINT offset = used;
        D3D11_MAPPED_SUBRESOURCE mapped = {};
        CHECK(ctx->Map(buffer.Get(), 0, offset ? D3D11_MAP_WRITE_NO_OVERWRITE : D3D11_MAP_WRITE_DISCARD, 0, &mapped));
        std::memcpy(static_cast<uint8_t*>(mapped.pData)+offset, src, bytes);
        ctx->Unmap(buffer.Get(),0);
        used += bytes;
        return offset;
    }
};

struct Renderer {
    ComPtr<ID3D11Device> device;
    ComPtr<ID3D11DeviceContext> context;
    ComPtr<IDXGIFactory2> factory;
    ComPtr<IDCompositionDevice> compositor;
    ComPtr<ID3D11VertexShader> vs;
    ComPtr<ID3D11PixelShader> ps;
    ComPtr<ID3D11InputLayout> layout;
    ComPtr<ID3D11Buffer> screen;
    ComPtr<ID3D11SamplerState> point, linear;
    ComPtr<ID3D11BlendState> blend;
    ComPtr<ID3D11RasterizerState> raster;
    std::unordered_map<uint64_t, Image> textures;
    std::unordered_map<HWND, Surface> surfaces;
    Stream vertices, indices;
    Surface* current = nullptr;

    Renderer() {
        CHECK(D3D11CreateDevice(nullptr,D3D_DRIVER_TYPE_HARDWARE,nullptr,D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            nullptr,0,D3D11_SDK_VERSION,&device,nullptr,&context));
        ComPtr<IDXGIDevice1> dx;
        CHECK(device.As(&dx));
        ComPtr<IDXGIAdapter> adapter;
        CHECK(dx->GetAdapter(&adapter));
        CHECK(adapter->GetParent(IID_PPV_ARGS(factory.GetAddressOf())));
        CHECK(DCompositionCreateDevice(dx.Get(), IID_PPV_ARGS(compositor.GetAddressOf())));
        CHECK(dx->SetMaximumFrameLatency(2));

        auto vs_code = compile("vs","vs_4_0");
        auto ps_code = compile("ps","ps_4_0");
        CHECK(device->CreateVertexShader(vs_code->GetBufferPointer(),vs_code->GetBufferSize(),nullptr,&vs));
        CHECK(device->CreatePixelShader(ps_code->GetBufferPointer(),ps_code->GetBufferSize(),nullptr,&ps));
        const D3D11_INPUT_ELEMENT_DESC fields[] = {
            {"POSITION",0,DXGI_FORMAT_R32G32_FLOAT,0,0,D3D11_INPUT_PER_VERTEX_DATA,0},
            {"TEXCOORD",0,DXGI_FORMAT_R32G32_FLOAT,0,8,D3D11_INPUT_PER_VERTEX_DATA,0},
            {"COLOR",0,DXGI_FORMAT_R8G8B8A8_UNORM,0,16,D3D11_INPUT_PER_VERTEX_DATA,0}
        };
        CHECK(device->CreateInputLayout(fields,3,vs_code->GetBufferPointer(),vs_code->GetBufferSize(),&layout));
        D3D11_BUFFER_DESC cb = {};
        cb.ByteWidth = 16;
        cb.Usage = D3D11_USAGE_DEFAULT;
        cb.BindFlags = D3D11_BIND_CONSTANT_BUFFER;
        CHECK(device->CreateBuffer(&cb,nullptr,&screen));

        D3D11_SAMPLER_DESC sampler = {};
        sampler.Filter = D3D11_FILTER_MIN_MAG_MIP_POINT;
        sampler.AddressU = sampler.AddressV = sampler.AddressW = D3D11_TEXTURE_ADDRESS_CLAMP;
        sampler.ComparisonFunc = D3D11_COMPARISON_NEVER;
        sampler.MaxAnisotropy = 1;
        CHECK(device->CreateSamplerState(&sampler,&point));
        sampler.Filter = D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT;
        CHECK(device->CreateSamplerState(&sampler,&linear));

        D3D11_BLEND_DESC bs = {};
        auto& b = bs.RenderTarget[0];
        b.BlendEnable = TRUE;
        b.SrcBlend = D3D11_BLEND_ONE;
        b.DestBlend = D3D11_BLEND_INV_SRC_ALPHA;
        b.BlendOp = D3D11_BLEND_OP_ADD;
        b.SrcBlendAlpha = D3D11_BLEND_INV_DEST_ALPHA;
        b.DestBlendAlpha = D3D11_BLEND_ONE;
        b.BlendOpAlpha = D3D11_BLEND_OP_ADD;
        b.RenderTargetWriteMask = D3D11_COLOR_WRITE_ENABLE_ALL;
        CHECK(device->CreateBlendState(&bs,&blend));

        D3D11_RASTERIZER_DESC rs = {};
        rs.FillMode = D3D11_FILL_SOLID;
        rs.CullMode = D3D11_CULL_NONE;
        rs.DepthClipEnable = TRUE;
        rs.ScissorEnable = TRUE;
        CHECK(device->CreateRasterizerState(&rs,&raster));
        context->IASetInputLayout(layout.Get());
        context->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        context->VSSetShader(vs.Get(),nullptr,0);
        context->VSSetConstantBuffers(0,1,screen.GetAddressOf());
        context->PSSetShader(ps.Get(),nullptr,0);
        context->PSSetConstantBuffers(0,1,screen.GetAddressOf());
        context->RSSetState(raster.Get());
        context->OMSetBlendState(blend.Get(),nullptr,UINT_MAX);
    }

    void texture(uint64_t id,const uint8_t* rgba,int w,int h,int x,int y,bool filtered) {
        REQUIRE(rgba && w>0 && h>0 && w<=16384 && h<=16384);
        auto it = textures.find(id);
        if (x<0 && (it==textures.end() || w!=it->second.width || h!=it->second.height)) {
            Image image = {};
            image.width=w;
            image.height=h;
            image.linear=filtered;
            D3D11_TEXTURE2D_DESC desc = {UINT(w),UINT(h),1,1,DXGI_FORMAT_R8G8B8A8_UNORM,{1,0},
                                      D3D11_USAGE_DEFAULT,D3D11_BIND_SHADER_RESOURCE,0,0};
            D3D11_SUBRESOURCE_DATA init = {rgba,UINT(w)*4,0};
            CHECK(device->CreateTexture2D(&desc,&init,&image.texture));
            CHECK(device->CreateShaderResourceView(image.texture.Get(),nullptr,&image.view));
            textures.insert_or_assign(id,std::move(image));
            return;
        }
        REQUIRE(it!=textures.end());
        auto& image = it->second;
        if (x<0) x=y=0;
        REQUIRE(y>=0 && x<=image.width-w && y<=image.height-h);
        D3D11_BOX bounds={UINT(x),UINT(y),0,UINT(x+w),UINT(y+h),1};
        context->UpdateSubresource(image.texture.Get(),0,&bounds,rgba,UINT(w)*4,0);
        image.linear=filtered;
    }

    Surface& surface(HWND hwnd, UINT w, UINT h) {
        auto it=surfaces.find(hwnd);
        if (it==surfaces.end()) {
            Surface next;
            DXGI_SWAP_CHAIN_DESC1 desc = {};
            desc.Width=w;
            desc.Height=h;
            desc.Format=DXGI_FORMAT_B8G8R8A8_UNORM;
            desc.SampleDesc.Count=1;
            desc.BufferUsage=DXGI_USAGE_RENDER_TARGET_OUTPUT;
            desc.BufferCount=2;
            desc.Scaling=DXGI_SCALING_STRETCH;
            desc.SwapEffect=DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL;
            desc.AlphaMode=DXGI_ALPHA_MODE_PREMULTIPLIED;
            CHECK(factory->CreateSwapChainForComposition(device.Get(),&desc,nullptr,&next.swap));
            CHECK(compositor->CreateTargetForHwnd(hwnd,TRUE,&next.target));
            CHECK(compositor->CreateVisual(&next.visual));
            CHECK(next.visual->SetContent(next.swap.Get()));
            CHECK(next.target->SetRoot(next.visual.Get()));
            CHECK(compositor->Commit());
            next.width=w;
            next.height=h;
            it=surfaces.emplace(hwnd,std::move(next)).first;
        }
        Surface& s=it->second;
        if (s.width!=w || s.height!=h) {
            context->OMSetRenderTargets(0,nullptr,nullptr);
            s.rtv.Reset();
            CHECK(s.swap->ResizeBuffers(0,w,h,DXGI_FORMAT_UNKNOWN,0));
            s.width=w;
            s.height=h;
        }
        if (!s.rtv) {
            ComPtr<ID3D11Texture2D> back;
            CHECK(s.swap->GetBuffer(0,IID_PPV_ARGS(back.GetAddressOf())));
            CHECK(device->CreateRenderTargetView(back.Get(),nullptr,&s.rtv));
        }
        return s;
    }

    void begin(HWND hwnd,int width,int height,float ppp) {
        REQUIRE(hwnd && ppp>0 && width>0 && width<=16384 && height>0 && height<=16384);
        current=nullptr;
        current=&surface(hwnd,UINT(width),UINT(height));
        D3D11_VIEWPORT viewport = {0,0,float(width),float(height),0,1};
        context->RSSetViewports(1,&viewport);
        context->OMSetRenderTargets(1,current->rtv.GetAddressOf(),nullptr);
        const float clear[4]={};
        context->ClearRenderTargetView(current->rtv.Get(),clear);
        const float data[4]={float(width)/ppp,float(height)/ppp,float(height),0};
        context->UpdateSubresource(screen.Get(),0,nullptr,data,0,0);
    }

    void draw(uint64_t id,const void* verts,int nv,const uint32_t* inds,int ni,D3D11_RECT clip) {
        REQUIRE(current);
        if (!nv || !ni || clip.left>=clip.right || clip.top>=clip.bottom) return;
        REQUIRE(verts && inds && nv>0 && nv<=16000000 && ni>0 && ni<=48000000);
        auto it=textures.find(id);
        REQUIRE(it!=textures.end());
        auto& image=it->second;
        const UINT stride=20;
        UINT vbase=vertices.upload(device.Get(),context.Get(),D3D11_BIND_VERTEX_BUFFER,verts,UINT(nv)*stride);
        UINT ibase=indices.upload(device.Get(),context.Get(),D3D11_BIND_INDEX_BUFFER,inds,UINT(ni)*4);
        context->IASetVertexBuffers(0,1,vertices.buffer.GetAddressOf(),&stride,&vbase);
        context->IASetIndexBuffer(indices.buffer.Get(),DXGI_FORMAT_R32_UINT,ibase);
        context->PSSetShaderResources(0,1,image.view.GetAddressOf());
        context->PSSetSamplers(0,1,(image.linear?linear:point).GetAddressOf());
        context->RSSetScissorRects(1,&clip);
        context->DrawIndexed(UINT(ni),0,0);
    }

    void capture(Surface& s,uint8_t* output) {
        ComPtr<ID3D11Texture2D> back, staging;
        CHECK(s.swap->GetBuffer(0,IID_PPV_ARGS(back.GetAddressOf())));
        D3D11_TEXTURE2D_DESC desc={s.width,s.height,1,1,DXGI_FORMAT_B8G8R8A8_UNORM,{1,0},
                                  D3D11_USAGE_STAGING,0,D3D11_CPU_ACCESS_READ,0};
        CHECK(device->CreateTexture2D(&desc,nullptr,&staging));
        context->CopyResource(staging.Get(),back.Get());
        D3D11_MAPPED_SUBRESOURCE mapped = {};
        CHECK(context->Map(staging.Get(),0,D3D11_MAP_READ,0,&mapped));
        for (UINT y=0;y<s.height;++y) {
            auto* in=static_cast<const uint8_t*>(mapped.pData)+size_t(y)*mapped.RowPitch;
            for (UINT x=0;x<s.width;++x,in+=4,output+=4) {
                output[0]=in[2];
                output[1]=in[1];
                output[2]=in[0];
                output[3]=in[3];
            }
        }
        context->Unmap(staging.Get(),0);
    }

    void end(uint8_t* screenshot) {
        REQUIRE(current);
        Surface& s=*current;
        current=nullptr;
        ID3D11ShaderResourceView* empty=nullptr;
        context->PSSetShaderResources(0,1,&empty);
        context->OMSetRenderTargets(0,nullptr,nullptr);
        if (screenshot) capture(s,screenshot);
        CHECK(s.swap->Present(0,0));
    }

    void detach(HWND hwnd) {
        auto it=surfaces.find(hwnd);
        if (it==surfaces.end()) return;
        if (current==&it->second) {
            context->OMSetRenderTargets(0,nullptr,nullptr);
            current=nullptr;
        }
        it->second.target->SetRoot(nullptr);
        it->second.visual->SetContent(nullptr);
        compositor->Commit();
        surfaces.erase(it);
        context->Flush();
    }
};
} // namespace

// Errors never cross the ABI. The caller can log dx_last_error and recreate a
// device after removal or switch to its fallback renderer.
extern "C" {
const char* __cdecl dx_last_error() noexcept { return failure; }
void* __cdecl dx_new() noexcept {
    try { return new Renderer(); }
    catch (Failed) { return nullptr; }
    catch (...) { out_of_memory(); return nullptr; }
}
void __cdecl dx_free(void* p) noexcept { delete static_cast<Renderer*>(p); }
void __cdecl dx_release(void* p,uint64_t id) noexcept {
    if (p) static_cast<Renderer*>(p)->textures.erase(id);
}
void __cdecl dx_detach(void* p,HWND hwnd) noexcept {
    if (p) static_cast<Renderer*>(p)->detach(hwnd);
}
#define DX_CALL(expr) \
    try { REQUIRE(p); static_cast<Renderer*>(p)->expr; return 1; } \
    catch (Failed) { return 0; } \
    catch (...) { out_of_memory(); return 0; }
int __cdecl dx_texture(void* p,uint64_t id,const uint8_t* rgba,int w,int h,int x,int y,int linear) noexcept {
    DX_CALL(texture(id,rgba,w,h,x,y,linear!=0))
}
int __cdecl dx_begin(void* p,HWND window,int w,int h,float pixels_per_point) noexcept {
    DX_CALL(begin(window,w,h,pixels_per_point))
}
int __cdecl dx_draw(void* p,uint64_t id,const void* v,int nv,const uint32_t* i,int ni,int left,int top,int right,int bottom) noexcept {
    DX_CALL(draw(id,v,nv,i,ni,D3D11_RECT{left,top,right,bottom}))
}
int __cdecl dx_end(void* p,uint8_t* screenshot_rgba) noexcept {
    DX_CALL(end(screenshot_rgba))
}
}
