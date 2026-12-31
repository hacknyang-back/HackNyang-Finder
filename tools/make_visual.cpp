// Own test drawings, slides and notes. The program only writes into the supplied empty test folder.
#include <windows.h>
#include <gdiplus.h>
#include <mfapi.h>
#include <mfidl.h>
#include <mfreadwrite.h>
#include <wrl/client.h>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>
#pragma comment(lib,"gdiplus")
#pragma comment(lib,"mfplat")
#pragma comment(lib,"mfreadwrite")
#pragma comment(lib,"mfuuid")
#pragma comment(lib,"ole32")
#pragma comment(lib,"mf")
using Microsoft::WRL::ComPtr;
using namespace Gdiplus;
#define TRY(x) do{auto status_=(x); if(status_!=0){fprintf(stderr,"line %d: %08x\n",__LINE__,(unsigned)status_);exit(1);}}while(0)
static std::wstring root;
static void slide(Bitmap& bmp,int type,int number=1,bool sub=false){
    Graphics g(&bmp);
    TRY(g.Clear(type==1?Color(246,222,197):Color(222,239,245)));
    SolidBrush ink(Color(17,39,62)), white(Color(241,246,248)),mint(Color(133,238,192));
    SolidBrush accent(type==1?Color(158,54,31):Color(20,91,112));
    Font head(L"Malgun Gothic",24,FontStyleBold,UnitPixel);
    Font body(L"Consolas",18,FontStyleRegular,UnitPixel);
    g.SetTextRenderingHint(TextRenderingHintAntiAliasGridFit);
    g.FillRectangle(&accent,0,0,512,5);
    std::wstring title=L"실습  "+std::to_wstring(number)+(type==1?L"     |     저장 장치":L"     |     도커 네트워크");
    g.DrawString(title.c_str(),-1,&head,PointF(24,18),&accent);
    g.FillRectangle(&ink,24,70,464,133);
    g.DrawString(type==1?L"$ lsblk -o NAME,SIZE":type==2?L"$ docker network lS":L"$ docker network ls",-1,&body,PointF(38,86),&white);
    g.DrawString(type==1?L"  nvme0n1   512G":type==3?L"  gateway   10.24.0.9":L"  gateway   10.24.0.8",-1,&body,PointF(38,119),&mint);
    g.DrawString(type==1?L"  sda       256G":L"  mode      bridge",-1,&body,PointF(38,152),&mint);
    g.FillRectangle(&accent,24,216,15+number*32,4);
    g.DrawString(sub?L"02    CHECK THE OUTPUT":L"01    READ THE EXAMPLE",-1,&body,PointF(24,239),&ink);
}
static CLSID encoder(const wchar_t* name){
    UINT n=0,bytes=0;
    TRY(GetImageEncodersSize(&n,&bytes));
    std::vector<BYTE> data(bytes);
    auto p=reinterpret_cast<ImageCodecInfo*>(data.data());
    TRY(GetImageEncoders(n,bytes,p));
    for(UINT i=0;i<n;i++)if(wcscmp(p[i].MimeType,name)==0)return p[i].Clsid;
    exit(2);
}
static void image(Bitmap& b,const wchar_t* name,int quality=0){
    CLSID enc=encoder(quality?L"image/jpeg":L"image/png");
    EncoderParameters options={};
    options.Count=1;options.Parameter[0]={EncoderQuality,1,EncoderParameterValueTypeLong,&quality};
    TRY(b.Save((root+name).c_str(),&enc,quality?&options:nullptr));
}
static void images(){
    Bitmap b(512,288,PixelFormat32bppARGB);
    slide(b,0);image(b,L"base.png");
    slide(b,2);image(b,L"command.png");
    slide(b,3);image(b,L"ip.png");
    Bitmap photo(512,288,PixelFormat32bppARGB);
    for(int y=0;y<288;y++)for(int x=0;x<512;x++){
        double z=sin(x*.022+y*.013)*cos(y*.027);
        photo.SetPixel(x,y,Color((BYTE)(121+87*z),(BYTE)(78+y*.5),(BYTE)(85+.22*x+32*z)));
    }
    image(photo,L"high.jpg",98);
    image(photo,L"low.jpg",55);
}
static void submit(IMFSinkWriter* writer,DWORD index,const BYTE* data,DWORD length,int frame){
    ComPtr<IMFSample> s;
    ComPtr<IMFMediaBuffer> b;
    TRY(MFCreateSample(&s));
    TRY(MFCreateMemoryBuffer(length,&b));
    BYTE* ptr;
    TRY(b->Lock(&ptr,nullptr,nullptr));
    memcpy(ptr,data,length);TRY(b->Unlock());
    TRY(b->SetCurrentLength(length));
    TRY(s->AddBuffer(b.Get()));
    TRY(s->SetSampleTime(2000000LL*frame));
    TRY(s->SetSampleDuration(2000000));
    TRY(writer->WriteSample(index,s.Get()));
}
static void video(const wchar_t* name,int mode,int seconds=12){
    ComPtr<IMFSinkWriter> sink;
    TRY(MFCreateSinkWriterFromURL((root+name).c_str(),nullptr,nullptr,&sink));
    DWORD v=0,a=0;
    ComPtr<IMFMediaType> t[4];
    for(int i=0;i<4;i++){
        TRY(MFCreateMediaType(&t[i]));
        TRY(t[i]->SetGUID(MF_MT_MAJOR_TYPE,i%2?MFMediaType_Audio:MFMediaType_Video));
        if(i%2){
            TRY(t[i]->SetGUID(MF_MT_SUBTYPE,i==1?MFAudioFormat_AAC:MFAudioFormat_PCM));
            TRY(t[i]->SetUINT32(MF_MT_AUDIO_SAMPLES_PER_SECOND,48000));
            TRY(t[i]->SetUINT32(MF_MT_AUDIO_NUM_CHANNELS,2));
            TRY(t[i]->SetUINT32(MF_MT_AUDIO_BITS_PER_SAMPLE,16));
            TRY(t[i]->SetUINT32(MF_MT_AUDIO_AVG_BYTES_PER_SECOND,i==1?12000:192000));
            if(i==3)TRY(t[i]->SetUINT32(MF_MT_AUDIO_BLOCK_ALIGNMENT,4));
        }else{
            TRY(t[i]->SetGUID(MF_MT_SUBTYPE,i==0?MFVideoFormat_H264:MFVideoFormat_RGB32));
            TRY(MFSetAttributeSize(t[i].Get(),MF_MT_FRAME_SIZE,512,288));
            TRY(MFSetAttributeRatio(t[i].Get(),MF_MT_FRAME_RATE,5,1));
            TRY(MFSetAttributeRatio(t[i].Get(),MF_MT_PIXEL_ASPECT_RATIO,1,1));
            TRY(t[i]->SetUINT32(MF_MT_INTERLACE_MODE,MFVideoInterlace_Progressive));
            if(i==0)TRY(t[i]->SetUINT32(MF_MT_AVG_BITRATE,1200000));
        }
    }
    TRY(sink->AddStream(t[0].Get(),&v));TRY(sink->AddStream(t[1].Get(),&a));
    TRY(sink->SetInputMediaType(v,t[2].Get(),nullptr));TRY(sink->SetInputMediaType(a,t[3].Get(),nullptr));
    TRY(sink->BeginWriting());
    Bitmap bmp(512,288,PixelFormat32bppRGB);
    std::vector<BYTE> pixels(512*288*4);
    for(int i=0;i<seconds*5;i++){
        int n=i/5;
        bool other=(mode==1 && n>=3)||(mode==3 && (n<4||n>=9));
        if(!(i%5)){
            slide(bmp,other?1:0,n+1,mode==2);
            BitmapData data={};Rect area(0,0,512,288);
            TRY(bmp.LockBits(&area,ImageLockModeRead,PixelFormat32bppRGB,&data));
            for(int y=0;y<288;y++)memcpy(pixels.data()+(287-y)*2048,(BYTE*)data.Scan0+y*data.Stride,2048);
            TRY(bmp.UnlockBits(&data));
        }
        submit(sink.Get(),v,pixels.data(),(DWORD)pixels.size(),i);
        short pcm[19200];
        for(int j=0;j<9600;j++)pcm[2*j]=pcm[2*j+1]=(short)(1700*sin(6.283185307*(other?810:220+i%8*65)*j/48000));
        submit(sink.Get(),a,(BYTE*)pcm,sizeof(pcm),i);
    }
    TRY(sink->Finalize());
}
int wmain(int argc,wchar_t** argv){
    if(argc!=2)return 2;
    root=std::wstring(argv[1])+L"\\";
    TRY(CoInitializeEx(nullptr,COINIT_MULTITHREADED));
    GdiplusStartupInput config;
    ULONG_PTR token;TRY(GdiplusStartup(&token,&config,nullptr));
    images();TRY(MFStartup(MF_VERSION));
    video(L"start.mp4",0);video(L"opening.mp4",1);video(L"sub.mp4",2);video(L"part.mp4",3);video(L"short.mp4",0,7);
    MFShutdown();GdiplusShutdown(token);CoUninitialize();
}
