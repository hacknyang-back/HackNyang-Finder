// 화면 그리기. Direct2D의 소프트웨어 대상을 DC에 붙여 쓴다. 그래픽 장치를 만들지 않아 가볍다.
#include <windows.h>
#include <d2d1.h>
#include <d2d1helper.h>
#include <dwrite.h>
#include <wincodec.h>
#include <shlwapi.h>
#include <wrl/client.h>
#include <map>
#include <vector>
#include <cmath>
using Microsoft::WRL::ComPtr;
namespace {
ComPtr<ID2D1Factory> d2d;
ComPtr<IDWriteFactory> dwrite;
ComPtr<ID2D1DCRenderTarget> target;
ComPtr<ID2D1SolidColorBrush> brush;
std::map<int,ComPtr<IDWriteTextFormat>> formats;
struct Picture { std::vector<BYTE> bits; UINT w=0,h=0; ComPtr<ID2D1Bitmap> bitmap; };
std::map<int,Picture> pictures;
D2D1_COLOR_F color(UINT32 c){return D2D1::ColorF(c&0xffffff,(c>>24)/255.f);}
IDWriteTextFormat* format(float size,int weight){
    int key=(int)(size*10)*1000+weight;
    auto& f=formats[key];
    if(!f){
        if(FAILED(dwrite->CreateTextFormat(L"Malgun Gothic",nullptr,(DWRITE_FONT_WEIGHT)weight,DWRITE_FONT_STYLE_NORMAL,DWRITE_FONT_STRETCH_NORMAL,size,L"ko-KR",&f)))return nullptr;
    }
    return f.Get();
}
bool make(){
    if(!d2d&&FAILED(D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED,d2d.GetAddressOf())))return false;
    if(!dwrite&&FAILED(DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED,__uuidof(IDWriteFactory),reinterpret_cast<IUnknown**>(dwrite.GetAddressOf()))))return false;
    if(!target){
        auto p=D2D1::RenderTargetProperties(D2D1_RENDER_TARGET_TYPE_SOFTWARE,D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM,D2D1_ALPHA_MODE_IGNORE),96,96);
        if(FAILED(d2d->CreateDCRenderTarget(&p,&target)))return false;
        if(FAILED(target->CreateSolidColorBrush(color(0xff000000),&brush)))return false;
    }
    return true;
}
}
extern "C" {
int fd_begin(HDC dc,int x,int y,int w,int h,float scale,UINT32 back) noexcept {
    if(w<=0||h<=0||!make())return 0;
    RECT r={x,y,x+w,y+h};
    if(FAILED(target->BindDC(dc,&r)))return 0;
    target->SetDpi(96*scale,96*scale);
    target->BeginDraw();
    target->SetTransform(D2D1::Matrix3x2F::Identity());
    target->SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
    target->Clear(color(back));
    return 1;
}
void fd_end() noexcept {
    if(target&&target->EndDraw()==D2DERR_RECREATE_TARGET){
        for(auto& p:pictures)p.second.bitmap.Reset();
        brush.Reset();target.Reset();
    }
}
void fd_shift(float x,float y) noexcept {target->SetTransform(D2D1::Matrix3x2F::Translation(x,y));}
void fd_box(float x,float y,float w,float h,float r,UINT32 fill,UINT32 line,float width) noexcept {
    auto rect=D2D1::RoundedRect(D2D1::RectF(x,y,x+w,y+h),r,r);
    if(fill>>24){brush->SetColor(color(fill));target->FillRoundedRectangle(rect,brush.Get());}
    if(line>>24&&width>0){
        float d=width/2;
        rect=D2D1::RoundedRect(D2D1::RectF(x+d,y+d,x+w-d,y+h-d),r,r);
        brush->SetColor(color(line));target->DrawRoundedRectangle(rect,brush.Get(),width);
    }
}
void fd_line(float a,float b,float c,float d,UINT32 paint,float width) noexcept {
    brush->SetColor(color(paint));target->DrawLine({a,b},{c,d},brush.Get(),width);
}
void fd_ring(float x,float y,float r,UINT32 fill,UINT32 line,float width) noexcept {
    auto e=D2D1::Ellipse({x,y},r,r);
    if(fill>>24){brush->SetColor(color(fill));target->FillEllipse(e,brush.Get());}
    if(line>>24){brush->SetColor(color(line));target->DrawEllipse(e,brush.Get(),width);}
}
void fd_shape(const float* p,UINT n,UINT32 fill,UINT32 line,float width) noexcept {
    ComPtr<ID2D1PathGeometry> g;ComPtr<ID2D1GeometrySink> s;
    if(n<2||FAILED(d2d->CreatePathGeometry(&g))||FAILED(g->Open(&s)))return;
    s->BeginFigure({p[0],p[1]},fill>>24?D2D1_FIGURE_BEGIN_FILLED:D2D1_FIGURE_BEGIN_HOLLOW);
    for(UINT i=1;i<n;i++)s->AddLine({p[i*2],p[i*2+1]});
    s->EndFigure(fill>>24?D2D1_FIGURE_END_CLOSED:D2D1_FIGURE_END_OPEN);
    if(FAILED(s->Close()))return;
    if(fill>>24){brush->SetColor(color(fill));target->FillGeometry(g.Get(),brush.Get());}
    if(line>>24){brush->SetColor(color(line));target->DrawGeometry(g.Get(),brush.Get(),width);}
}
// mode: 1 가운데, 2 오른쪽, 4 여러 줄, 8 세로 가운데, 16 재기만. 돌려주는 값은 폭(한 줄)이나 높이(여러 줄).
float fd_text(const wchar_t* s,UINT n,float x,float y,float w,float h,float size,int weight,UINT32 paint,UINT mode,const UINT32* marks,UINT pairs,UINT32 tint,UINT32 under) noexcept {
    if(!make()||w<=0)return 0;
    auto f=format(size,weight);
    ComPtr<IDWriteTextLayout> l;
    if(!f||FAILED(dwrite->CreateTextLayout(s,n,f,w,h,&l)))return 0;
    l->SetWordWrapping(mode&4?DWRITE_WORD_WRAPPING_WRAP:DWRITE_WORD_WRAPPING_NO_WRAP);
    l->SetTextAlignment(mode&1?DWRITE_TEXT_ALIGNMENT_CENTER:mode&2?DWRITE_TEXT_ALIGNMENT_TRAILING:DWRITE_TEXT_ALIGNMENT_LEADING);
    l->SetParagraphAlignment(mode&8?DWRITE_PARAGRAPH_ALIGNMENT_CENTER:DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
    // 파일 이름 때문에 글자 방향이 뒤집히지 않게 한다.
    l->SetReadingDirection(DWRITE_READING_DIRECTION_LEFT_TO_RIGHT);
    if(mode&4)l->SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM,size*1.5f,size*1.15f);
    DWRITE_TRIMMING trim={DWRITE_TRIMMING_GRANULARITY_CHARACTER,0,0};
    ComPtr<IDWriteInlineObject> dots;
    dwrite->CreateEllipsisTrimmingSign(f,&dots);
    l->SetTrimming(&trim,dots.Get());
    DWRITE_TEXT_METRICS m={};
    for(UINT i=0;i<pairs;i++){
        DWRITE_TEXT_RANGE r={marks[i*2],marks[i*2+1]-marks[i*2]};
        l->SetFontWeight(DWRITE_FONT_WEIGHT_BOLD,r);
    }
    l->GetMetrics(&m);
    if(mode&16)return mode&4?m.height:m.widthIncludingTrailingWhitespace;
    for(UINT i=0;i<pairs;i++){
        DWRITE_TEXT_RANGE r={marks[i*2],marks[i*2+1]-marks[i*2]};
        if(under>>24){
            DWRITE_HIT_TEST_METRICS hit[16];UINT32 got=0;
            if(SUCCEEDED(l->HitTestTextRange(r.startPosition,r.length,x,y,hit,16,&got))){
                brush->SetColor(color(under));
                for(UINT k=0;k<got;k++){
                    if(hit[k].top-y+hit[k].height>h+2||hit[k].left-x>w)continue;
                    target->FillRoundedRectangle(D2D1::RoundedRect(D2D1::RectF(hit[k].left-1,hit[k].top+hit[k].height*.08f,min(hit[k].left+hit[k].width+1,x+w),hit[k].top+hit[k].height*.94f),3,3),brush.Get());
                }
            }
        }
    }
    if(tint>>24)for(UINT i=0;i<pairs;i++){
        ComPtr<ID2D1SolidColorBrush> b;
        DWRITE_TEXT_RANGE r={marks[i*2],marks[i*2+1]-marks[i*2]};
        if(SUCCEEDED(target->CreateSolidColorBrush(color(tint),&b)))l->SetDrawingEffect(b.Get(),r);
    }
    brush->SetColor(color(paint));
    target->PushAxisAlignedClip(D2D1::RectF(x,y-2,x+w+1,y+h+2),D2D1_ANTIALIAS_MODE_ALIASED);
    target->DrawTextLayout({x,y},l.Get(),brush.Get(),D2D1_DRAW_TEXT_OPTIONS_CLIP|D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
    target->PopAxisAlignedClip();
    return mode&4?m.height:m.widthIncludingTrailingWhitespace;
}
int fd_pixels(int id,const BYTE* bits,UINT w,UINT h) noexcept {
    Picture p;p.w=w;p.h=h;p.bits.assign(bits,bits+(size_t)w*h*4);
    for(size_t i=0;i<p.bits.size();i+=4){
        UINT a=p.bits[i+3];
        for(int k=0;k<3;k++)p.bits[i+k]=(BYTE)(p.bits[i+k]*a/255);
    }
    pictures[id]=std::move(p);
    return 1;
}
int fd_load(int id,const BYTE* data,UINT size) noexcept {
    ComPtr<IStream> s;s.Attach(SHCreateMemStream(data,size));
    ComPtr<IWICBitmapDecoder> d;ComPtr<IWICBitmapFrameDecode> f;ComPtr<IWICFormatConverter> c;
    if(!s||FAILED(CoCreateInstance(CLSID_WICPngDecoder,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&d)))||FAILED(d->Initialize(s.Get(),WICDecodeMetadataCacheOnDemand))||FAILED(d->GetFrame(0,&f))||FAILED(CoCreateInstance(CLSID_WICDefaultFormatConverter,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&c)))||FAILED(c->Initialize(f.Get(),GUID_WICPixelFormat32bppPBGRA,WICBitmapDitherTypeNone,nullptr,0,WICBitmapPaletteTypeCustom)))return 0;
    Picture p;
    if(FAILED(c->GetSize(&p.w,&p.h))||p.w>4096||p.h>4096)return 0;
    p.bits.resize((size_t)p.w*p.h*4);
    if(FAILED(c->CopyPixels(nullptr,p.w*4,(UINT)p.bits.size(),p.bits.data())))return 0;
    pictures[id]=std::move(p);
    return 1;
}
void fd_forget(int id) noexcept {pictures.erase(id);}
// 비율을 지켜 가운데에 그린다.
int fd_picture(int id,float x,float y,float w,float h) noexcept {
    auto it=pictures.find(id);
    if(it==pictures.end())return 0;
    auto& p=it->second;
    if(!p.bitmap&&FAILED(target->CreateBitmap({p.w,p.h},p.bits.data(),p.w*4,D2D1::BitmapProperties(D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM,D2D1_ALPHA_MODE_PREMULTIPLIED)),&p.bitmap)))return 0;
    float k=min(w/p.w,h/p.h);
    float a=p.w*k,b=p.h*k;
    x+=(w-a)/2;y+=(h-b)/2;
    target->DrawBitmap(p.bitmap.Get(),D2D1::RectF(x,y,x+a,y+b),1,D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
    return 1;
}
void fd_close() noexcept {pictures.clear();formats.clear();brush.Reset();target.Reset();dwrite.Reset();d2d.Reset();}
}
