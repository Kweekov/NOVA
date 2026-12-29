#include "../../nova-rs/native/dx.cpp"
#include <vector>
#include <cstdlib>
#define test(x) do{if (!(x)){fprintf(stderr,"test failure line %d %s (win32=%lu)\n",__LINE__,dx_last_error(),GetLastError());exit(2);}}while(0)
struct Vertex {float x,y,u,v; uint32_t color;};
int main(){
    test(SUCCEEDED(CoInitializeEx(nullptr,COINIT_APARTMENTTHREADED)));
    WNDCLASSW cls={};cls.lpfnWndProc=DefWindowProcW;cls.lpszClassName=L"NOVA_TEST"; cls.hInstance=GetModuleHandleW(nullptr); test(RegisterClassW(&cls));
    HWND hwnd[2]={};
    for(auto& h:hwnd) {
        h=CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP|WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,cls.lpszClassName,L"",WS_POPUP,0,0,609,457,nullptr,nullptr,cls.hInstance,nullptr);
        test(h);
    }
    void* g=dx_new();test(g);
    uint8_t red[4]={219,0,0,255}, green[4]={0,222,0,255};
    test(dx_texture(g,1,red,1,1,-1,0,0));
    test(dx_texture(g,2,green,1,1,-1,0,1));
    std::vector<uint32_t> screen(609*457);
    Vertex v[]={{0,0,0,0,~0u},{120,0,1,0,~0u},{120,120,1,1,~0u},{0,120,0,1,~0u}};
    uint32_t index[]={0,1,2,2,3,0};
    for(int k=0;k<8;k++) {
        int w=609-k,h=457-k;
        float dpi=k<2?1.f:1.5f;
        test(dx_begin(g,hwnd[k%2],w,h,dpi));
        test(dx_draw(g,1,v,4,index,6,0,0,w,h));
        test(dx_draw(g,2,v,4,index,6,31,76,88,99));
        test(dx_end(g,(uint8_t*)screen.data()));
        test(screen[0]==(k<4?0xff0000dbu:0xff00de00u));
        test(screen[87*w+32]==0xff00de00u);
        test(screen[143*w+20]==(k<2?0u:(k<4?0xff0000dbu:0xff00de00u)));
        test(screen[w*h-1]==0);
        if(k==3)test(dx_texture(g,1,green,1,1,0,0,0));
        if(k==4)dx_detach(g,hwnd[k%2]);
    }
    dx_release(g,1);dx_release(g,2);
    for(auto h:hwnd){dx_detach(g,h);DestroyWindow(h);}
    dx_free(g);
    CoUninitialize(); fprintf(stderr,"DX11 + DComp offscreen test passed\n");
}
