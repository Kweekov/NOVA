// Same offscreen BGRA scene, no presentation / activation / network.
// Run this from build.ps1 and compare.ps1 with a 609 x 457 PNG.
#define NOMINMAX
#include <windows.h>
#include <psapi.h>
#include <wincodec.h>
#include <d3d11.h>
#include <dxgi1_4.h>
#include <d2d1.h>
#include <GL/gl.h>
#include <wrl/client.h>
#include <cstdio>
#include <vector>
#include <cstring>
#include <algorithm>
#include <cstdlib>

using Microsoft::WRL::ComPtr;
constexpr UINT W = 609, H = 457;
constexpr auto format = DXGI_FORMAT_B8G8R8A8_UNORM;
constexpr GLenum bgra = 0x80e1;
void fail(int line, unsigned code) {
    fprintf(stderr, "error on line %d: %08X\n", line, code);
    exit(2);
}
#define check(x) do { HRESULT hr_ = (x); if(FAILED(hr_)) fail(__LINE__,hr_); }while(0)
#define need(x) do { if(!(x)) fail(__LINE__, GetLastError()); }while(0)
void glCheck(int line) {if(auto e=glGetError()) fail(line,e);}
ComPtr<IDXGIAdapter3> adapter;
const char* api;
void record(const char* stage, int sample) {
    PROCESS_MEMORY_COUNTERS_EX2 p = {}; p.cb = sizeof p;
    need(GetProcessMemoryInfo(GetCurrentProcess(), (PROCESS_MEMORY_COUNTERS*)&p, sizeof p));
    need(p.PrivateWorkingSetSize > 0);
    DXGI_QUERY_VIDEO_MEMORY_INFO l={},s={};
    check(adapter->QueryVideoMemoryInfo(0,DXGI_MEMORY_SEGMENT_GROUP_LOCAL,&l));
    check(adapter->QueryVideoMemoryInfo(0,DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL,&s));
    printf("%s,%s,%d,%llu,%llu,%llu,%llu\n",api,stage,sample,
        p.PrivateWorkingSetSize,p.PrivateUsage,l.CurrentUsage,s.CurrentUsage); fflush(stdout);
}
std::vector<BYTE> decode(const wchar_t* name) {
    ComPtr<IWICImagingFactory> f;
    check(CoCreateInstance(CLSID_WICImagingFactory, nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&f)));
    ComPtr<IWICBitmapDecoder> file;
    check(f->CreateDecoderFromFilename(name,nullptr,GENERIC_READ,WICDecodeMetadataCacheOnLoad,&file));
    ComPtr<IWICBitmapFrameDecode> frame;
    check(file->GetFrame(0,&frame));
    UINT w=0,h=0; check(frame->GetSize(&w,&h));
    if(w!=W||h!=H){fprintf(stderr,"expected %u x %u, got %u x %u\n",W,H,w,h); exit(2);}
    ComPtr<IWICFormatConverter> convert;
    check(f->CreateFormatConverter(&convert));
    check(convert->Initialize(frame.Get(),GUID_WICPixelFormat32bppPBGRA,WICBitmapDitherTypeNone,nullptr,0,WICBitmapPaletteTypeCustom));
    std::vector<BYTE> pixels(w*h*4);
    check(convert->CopyPixels(nullptr,w*4,(UINT)pixels.size(),pixels.data()));
    return pixels;
}
struct D2D {
    ComPtr<ID3D11Device> dev;
    ComPtr<ID3D11DeviceContext> ctx;
    ComPtr<ID3D11Texture2D> surface;
    ComPtr<ID2D1Factory> factory;
    ComPtr<ID2D1RenderTarget> rt;
    ComPtr<ID2D1Bitmap> bitmap;
    ComPtr<ID2D1SolidColorBrush> brush;
    D2D() {
        check(D3D11CreateDevice(adapter.Get(),D3D_DRIVER_TYPE_UNKNOWN,nullptr,D3D11_CREATE_DEVICE_BGRA_SUPPORT,nullptr,0,D3D11_SDK_VERSION,&dev,nullptr,&ctx));
        D3D11_TEXTURE2D_DESC desc={W,H,1,1,format,{1,0},D3D11_USAGE_DEFAULT,D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE,0,0};
        check(dev->CreateTexture2D(&desc,nullptr,&surface));
        ComPtr<IDXGISurface> dx; check(surface.As(&dx));
        check(D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, factory.GetAddressOf()));
        auto props=D2D1::RenderTargetProperties(D2D1_RENDER_TARGET_TYPE_HARDWARE,
              D2D1::PixelFormat(format,D2D1_ALPHA_MODE_PREMULTIPLIED),96,96);
        check(factory->CreateDxgiSurfaceRenderTarget(dx.Get(),&props,&rt));
        rt->SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
    }
    void upload(const BYTE* pixels) {
        auto props=D2D1::BitmapProperties(D2D1::PixelFormat(format,D2D1_ALPHA_MODE_PREMULTIPLIED),96,96);
        check(rt->CreateBitmap(D2D1::SizeU(W,H),pixels,W*4,props,&bitmap));
        check(rt->CreateSolidColorBrush(D2D1::ColorF(0xf08050),&brush));
    }
    void begin() {
        rt->BeginDraw(); rt->Clear(D2D1::ColorF(0,0.f));
        rt->DrawBitmap(bitmap.Get(), D2D1::RectF(0,0,W,H),1,D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR);
    }
    void rect(int x,int y,int w,int h) {rt->FillRectangle(D2D1::RectF(float(x),float(y),float(x+w),float(y+h)),brush.Get());}
    void end() {check(rt->EndDraw()); ctx->Flush();}
    std::vector<BYTE> readback() {
        D3D11_TEXTURE2D_DESC desc={W,H,1,1,format,{1,0},D3D11_USAGE_STAGING,0,D3D11_CPU_ACCESS_READ,0};
        ComPtr<ID3D11Texture2D> dst; check(dev->CreateTexture2D(&desc,nullptr,&dst));
        ctx->CopyResource(dst.Get(),surface.Get());
        D3D11_MAPPED_SUBRESOURCE map={}; check(ctx->Map(dst.Get(),0,D3D11_MAP_READ,0,&map));
        std::vector<BYTE> out(W*H*4);
        for(unsigned i=0;i<H;++i) memcpy(out.data()+i*W*4,(BYTE*)map.pData+i*map.RowPitch,W*4);
        ctx->Unmap(dst.Get(),0); return out;
    }
};
template<typename T> T load(const char* name) {
    auto pointer=wglGetProcAddress(name); need(pointer);
    return reinterpret_cast<T>(pointer);
}
struct GL {
    struct Vertex {float x,y,u,v; unsigned color;};
    Vertex verts[65*6];
    int count=0;
    using BufferData=void(APIENTRY*)(GLenum,ptrdiff_t,const void*,GLenum);
    BufferData stream=nullptr;
    unsigned shader(GLenum kind, const char* code) {
        auto id=load<GLuint(APIENTRY*)(GLenum)>("glCreateShader")(kind);
        load<void(APIENTRY*)(GLuint,GLsizei,const char*const*,const int*)>("glShaderSource")(id,1,&code,nullptr);
        load<void(APIENTRY*)(GLuint)>("glCompileShader")(id);
        int ok=0;
        load<void(APIENTRY*)(GLuint,GLenum,GLint*)>("glGetShaderiv")(id,0x8B81,&ok);
        need(ok); return id;
    }

    HDC dc;
    HGLRC rc;
    GL(HWND hwnd) {
        dc=GetDC(hwnd); need(dc);
        PIXELFORMATDESCRIPTOR pf={}; pf.nSize=sizeof pf; pf.nVersion=1;
        pf.dwFlags=PFD_DRAW_TO_WINDOW|PFD_SUPPORT_OPENGL;
        pf.iPixelType=PFD_TYPE_RGBA; pf.cColorBits=32; pf.cAlphaBits=8;
        int idx=ChoosePixelFormat(dc,&pf); need(idx); need(SetPixelFormat(dc,idx,&pf));
        rc=wglCreateContext(dc); need(rc); need(wglMakeCurrent(dc,rc));
        fprintf(stderr,"GL version %s\n",glGetString(GL_VERSION));
        auto renderer=(const char*)glGetString(GL_RENDERER); need(renderer);
        fprintf(stderr,"GL %s\n",renderer);
        need(!strstr(renderer,"GDI Generic"));
        auto gen=(void (APIENTRY*)(int,GLuint*))wglGetProcAddress("glGenFramebuffers");
        auto bind=(void (APIENTRY*)(GLenum,GLuint))wglGetProcAddress("glBindFramebuffer");
        auto attach=(void (APIENTRY*)(GLenum,GLenum,GLenum,GLuint,int))wglGetProcAddress("glFramebufferTexture2D");
        auto status=(GLenum (APIENTRY*)(GLenum))wglGetProcAddress("glCheckFramebufferStatus");
        need(gen && bind && attach && status);
        GLuint dst=0,fb=0; glGenTextures(1,&dst); glBindTexture(GL_TEXTURE_2D,dst);
        glTexImage2D(GL_TEXTURE_2D,0,GL_RGBA8,W,H,0,bgra,GL_UNSIGNED_BYTE,nullptr);
        gen(1,&fb); bind(0x8d40,fb);
        attach(0x8d40,0x8ce0,GL_TEXTURE_2D,dst,0);
        need(status(0x8d40)==0x8cd5);
        glViewport(0,0,W,H);
        glDisable(GL_DITHER); glCheck(__LINE__);
        auto prog=load<GLuint(APIENTRY*)()>("glCreateProgram")();
        auto attachShader=load<void(APIENTRY*)(GLuint,GLuint)>("glAttachShader");
        attachShader(prog,shader(0x8b31,R"(#version 330 core
layout(location=0) in vec2 pos;
layout(location=1) in vec2 uv;
layout(location=2) in vec4 color;
out vec2 tex;
out vec4 col;
void main(){
    gl_Position=vec4((pos/vec2(609.0,457.0))*vec2(2.0,-2.0)+vec2(-1,1),0,1);
    tex=uv; col=color;
})"));
        attachShader(prog,shader(0x8b30,R"(#version 330 core
uniform sampler2D img;
in vec2 tex;
in vec4 col;
out vec4 frag;
void main(){frag=tex.x<0 ? col : texture(img,tex)*col;}
)"));
        load<void(APIENTRY*)(GLuint)>("glLinkProgram")(prog);
        int ok=0;load<void(APIENTRY*)(GLuint,GLenum,GLint*)>("glGetProgramiv")(prog,0x8b82,&ok); need(ok);
        load<void(APIENTRY*)(GLuint)>("glUseProgram")(prog);
        GLuint vao=0,vbo=0;
        load<void(APIENTRY*)(int,GLuint*)>("glGenVertexArrays")(1,&vao);
        load<void(APIENTRY*)(GLuint)>("glBindVertexArray")(vao);
        load<void(APIENTRY*)(int,GLuint*)>("glGenBuffers")(1,&vbo);
        load<void(APIENTRY*)(GLenum,GLuint)>("glBindBuffer")(0x8892,vbo);
        auto pointer=load<void(APIENTRY*)(GLuint,GLint,GLenum,GLboolean,int,const void*)>("glVertexAttribPointer");
        pointer(0,2,GL_FLOAT,GL_FALSE,sizeof(Vertex),nullptr);
        pointer(1,2,GL_FLOAT,GL_FALSE,sizeof(Vertex),(void*)8);
        pointer(2,4,GL_UNSIGNED_BYTE,GL_TRUE,sizeof(Vertex),(void*)16);
        auto enable=load<void(APIENTRY*)(GLuint)>("glEnableVertexAttribArray");
        enable(0);enable(1);enable(2);
        stream=load<BufferData>("glBufferData");
        glCheck(__LINE__);
    }
    void upload(const BYTE* pixels) {
        GLuint image=0; glGenTextures(1,&image); glBindTexture(GL_TEXTURE_2D,image);
        glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_NEAREST);
        glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_NEAREST);
        glTexImage2D(GL_TEXTURE_2D,0,GL_RGBA8,W,H,0,bgra,GL_UNSIGNED_BYTE,pixels);
        glCheck(__LINE__);
    }
    void begin() {
        glClearColor(0,0,0,0); glClear(GL_COLOR_BUFFER_BIT);
        count=0;
        quad(0,0,W,H,0,1,0xffffffff);
    }
    void quad(float x,float y,float x2,float y2,float uv_min,float uv_max,unsigned color) {
        Vertex a={x,y,uv_min,uv_min,color},b={x2,y,uv_max,uv_min,color};
        Vertex c={x2,y2,uv_max,uv_max,color},d={x,y2,uv_min,uv_max,color};
        verts[count++]=a;verts[count++]=b;verts[count++]=c;
        verts[count++]=a;verts[count++]=c;verts[count++]=d;
    }
    void rect(int x,int y,int w,int h){quad(float(x),float(y),float(x+w),float(y+h),-1,-1,0xff5080f0);}
    void end(){
        stream(0x8892,count*sizeof(Vertex),verts,0x88e0);
        glDrawArrays(GL_TRIANGLES,0,count);
        glFlush();glCheck(__LINE__);
    }
    std::vector<BYTE> readback() {
        std::vector<BYTE> pixels(W*H*4);
        glReadPixels(0,0,W,H,bgra,GL_UNSIGNED_BYTE,pixels.data());glCheck(__LINE__);
        for(unsigned i=0;i<H/2;++i) std::swap_ranges(pixels.begin()+i*W*4,pixels.begin()+(i+1)*W*4,pixels.begin()+(H-1-i)*W*4);
        return pixels;
    }
    ~GL(){wglMakeCurrent(nullptr,nullptr);wglDeleteContext(rc);}
};
template<typename T> void run(T& gfx,const std::vector<BYTE>& pixels) {
    record("initialized",0);
    gfx.upload(pixels.data()); record("uploaded",0);
    auto draw=[&](int frame) {
        gfx.begin();
        if(frame>=0) for(int i=0;i<64;i++) gfx.rect(20+i*4,246,2,1+(i*11+frame*7)%13);
        gfx.end();
    };
    for(int stage=0;stage<2;stage++) {
        for(int i=0;i<75;i++){
            draw(stage?i:-1); Sleep(18);
            if(i>=30 && i%5==0) record(stage?"animated":"static",i);
        }
    }
    // Read back only after all measurements, verify source and animated frames.
    draw(-1); need(gfx.readback()==pixels);
    draw(74); auto expected=pixels;
    for(int i=0;i<64;i++) for(int y=246;y<247+(i*11+74*7)%13;y++)
        for(int x=20+i*4;x<22+i*4;x++) memcpy(expected.data()+4*(y*W+x),"\x50\x80\xf0\xff",4);
    need(gfx.readback()==expected);
    fprintf(stderr,"%s pixel checks OK\n",api);
}
int wmain(int argc,wchar_t**argv) {
    if(argc!=3 || (wcscmp(argv[1],L"gl") && wcscmp(argv[1],L"d2d"))) return 1;
    api=wcscmp(argv[1],L"gl")?"d2d":"gl";
    check(CoInitializeEx(nullptr,COINIT_MULTITHREADED));
    ComPtr<IDXGIFactory1> f; check(CreateDXGIFactory1(IID_PPV_ARGS(&f)));
    ComPtr<IDXGIAdapter1> gpu; check(f->EnumAdapters1(0,&gpu)); check(gpu.As(&adapter));
    DXGI_ADAPTER_DESC1 desc={}; check(gpu->GetDesc1(&desc));
    need(!(desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE));
    fprintf(stderr,"DXGI %ls\n",desc.Description);
    WNDCLASSW cls={}; cls.style=CS_OWNDC;cls.lpfnWndProc=DefWindowProcW;
    cls.hInstance=GetModuleHandleW(nullptr);cls.lpszClassName=L"ABRender";
    need(RegisterClassW(&cls));
    auto hwnd=CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,cls.lpszClassName,L"",WS_POPUP,0,0,W,H,nullptr,nullptr,cls.hInstance,nullptr);
    need(hwnd);
    record("common",0);
    auto pixels=decode(argv[2]);record("decoded",0);
    if(!strcmp(api,"gl")) {GL g(hwnd);run(g,pixels);} else {D2D d;run(d,pixels);}
    DestroyWindow(hwnd); adapter.Reset();gpu.Reset();f.Reset();CoUninitialize();
}
