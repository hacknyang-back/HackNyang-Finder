// This translation unit runs only in the limited decoder child. No filenames or URLs.
#include <windows.h>
#include <mfapi.h>
#include <mfidl.h>
#include <mfreadwrite.h>
#include <shlwapi.h>
#include <wrl/client.h>
using Microsoft::WRL::ComPtr;
#define TRY(x) do {if(FAILED(x))return 0;}while(0)

// Load system components only in the decoder, after the parent has imposed limits.
template<class F> static F resolve(HMODULE module,const char *name) {
    FARPROC address=module?GetProcAddress(module,name):nullptr;
    F result=nullptr;
    static_assert(sizeof(result)==sizeof(address));
    memcpy(&result,&address,sizeof(result));
    return result;
}
struct Media {
    HMODULE plat=LoadLibraryExW(L"mfplat.dll",nullptr,LOAD_LIBRARY_SEARCH_SYSTEM32);
    HMODULE rw=LoadLibraryExW(L"mfreadwrite.dll",nullptr,LOAD_LIBRARY_SEARCH_SYSTEM32);
    decltype(&MFStartup) start=resolve<decltype(&MFStartup)>(plat,"MFStartup");
    decltype(&MFShutdown) stop=resolve<decltype(&MFShutdown)>(plat,"MFShutdown");
    decltype(&MFCreateMediaType) type=resolve<decltype(&MFCreateMediaType)>(plat,"MFCreateMediaType");
    decltype(&MFCreateMFByteStreamOnStream) stream=resolve<decltype(&MFCreateMFByteStreamOnStream)>(plat,"MFCreateMFByteStreamOnStream");
    decltype(&MFCreateSourceReaderFromByteStream) reader=resolve<decltype(&MFCreateSourceReaderFromByteStream)>(rw,"MFCreateSourceReaderFromByteStream");
    ~Media(){if(rw)FreeLibrary(rw);if(plat)FreeLibrary(plat);}
};
static DWORD read_pcm(const Media& media,const BYTE *src,DWORD bytes,short *out,DWORD capacity,UINT32 rate) {
    ComPtr<IStream> stream;
    stream.Attach(SHCreateMemStream(src,bytes));
    if(!stream)return 0;
    ComPtr<IMFByteStream> input;
    TRY(media.stream(stream.Get(),&input));
    ComPtr<IMFAttributes> properties;
    TRY(input.As(&properties));
    TRY(properties->SetString(MF_BYTESTREAM_CONTENT_TYPE,rate?L"audio/mpeg":L"video/mp4"));
    ComPtr<IMFSourceReader> reader;
    TRY(media.reader(input.Get(),nullptr,&reader));
    constexpr DWORD audio=static_cast<DWORD>(MF_SOURCE_READER_FIRST_AUDIO_STREAM);
    if(!rate){
        TRY(reader->SetStreamSelection(static_cast<DWORD>(MF_SOURCE_READER_ALL_STREAMS),FALSE));
        TRY(reader->SetStreamSelection(audio,TRUE));
    }
    ComPtr<IMFMediaType> want,type;
    TRY(media.type(&want));
    TRY(want->SetGUID(MF_MT_MAJOR_TYPE,MFMediaType_Audio));
    TRY(want->SetGUID(MF_MT_SUBTYPE,MFAudioFormat_PCM));
    TRY(reader->SetCurrentMediaType(audio,nullptr,want.Get()));
    TRY(reader->GetCurrentMediaType(audio,&type));
    UINT32 channels,bits,hz,stride;
    GUID format;
    TRY(type->GetGUID(MF_MT_SUBTYPE,&format));
    TRY(type->GetUINT32(MF_MT_AUDIO_NUM_CHANNELS,&channels));
    TRY(type->GetUINT32(MF_MT_AUDIO_BITS_PER_SAMPLE,&bits));
    TRY(type->GetUINT32(MF_MT_AUDIO_SAMPLES_PER_SECOND,&hz));
    TRY(type->GetUINT32(MF_MT_AUDIO_BLOCK_ALIGNMENT,&stride));
    if(!rate)rate=hz;
    if(format!=MFAudioFormat_PCM || bits!=16 || (channels!=1 && channels!=2)
       || stride!=2*channels || hz!=rate || rate<32000 || rate>48000)return 0;
    DWORD used=0,phase=0;
    int sum=0,count=0;
    for(DWORD step=0;step<100000;++step){
        ComPtr<IMFSample> sample;
        DWORD flags=0;
        TRY(reader->ReadSample(audio,0,nullptr,&flags,nullptr,&sample));
        if(flags & ~MF_SOURCE_READERF_ENDOFSTREAM)return 0;
        if(sample) {
            ComPtr<IMFMediaBuffer> buffer;
            TRY(sample->ConvertToContiguousBuffer(&buffer));
            BYTE *data=nullptr;
            DWORD n=0;
            TRY(buffer->Lock(&data,nullptr,&n));
            bool good=data && n%stride==0 && n<=(1<<22);
            for(DWORD i=0;good && i<n;i+=stride){
                short pair[2]={};
                memcpy(pair,data+i,stride);
                sum+=pair[0]+pair[1]; count+=channels;
                phase+=11025;
                if(phase>=rate){
                    if(used>=capacity){good=false;break;}
                    out[used++]=static_cast<short>(sum/count);
                    phase-=rate;sum=count=0;
                }
            }
            TRY(buffer->Unlock());
            if(!good)return 0;
        }
        if(flags & MF_SOURCE_READERF_ENDOFSTREAM)return used;
    }
    return 0;
}

extern "C" DWORD finder_decode(const BYTE *src,DWORD bytes,short *out,DWORD capacity,UINT32 rate) noexcept {
    TRY(CoInitializeEx(nullptr,COINIT_MULTITHREADED));
    DWORD n=0;
    Media media;
    if(media.start && media.stop && media.type && media.stream && media.reader && SUCCEEDED(media.start(MF_VERSION,MFSTARTUP_FULL))){
        n=read_pcm(media,src,bytes,out,capacity,rate);
        media.stop();
    }
    CoUninitialize();
    return n;
}
#ifdef FINDER_VIDEO
#include "../visual/video.inc"
#endif
