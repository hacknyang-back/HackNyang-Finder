// Only used for self-made test music. Read raw 44.1 kHz stereo PCM from stdin.
#include <windows.h>
#include <mfapi.h>
#include <mfidl.h>
#include <mfreadwrite.h>
#include <wrl/client.h>
#include <stdio.h>
#include <initializer_list>
#include <io.h>
#include <fcntl.h>
using Microsoft::WRL::ComPtr;
#define TRY(x) do {HRESULT hr_=(x);if(FAILED(hr_)){fprintf(stderr,"%d: %08lx\n",__LINE__,hr_);return 1;}}while(0)
int wmain(int argc,wchar_t** argv) {
    if(argc!=3)return 2;
    _setmode(_fileno(stdin),_O_BINARY);
    TRY(CoInitializeEx(nullptr,COINIT_MULTITHREADED));
    TRY(MFStartup(MF_VERSION));
    {
        ComPtr<IMFSinkWriter> writer;
        TRY(MFCreateSinkWriterFromURL(argv[1],nullptr,nullptr,&writer));
        DWORD index=0;
        for (bool compressed:{true,false}){
            ComPtr<IMFMediaType> t;
            TRY(MFCreateMediaType(&t));
            TRY(t->SetGUID(MF_MT_MAJOR_TYPE,MFMediaType_Audio));
            TRY(t->SetGUID(MF_MT_SUBTYPE,compressed?MFAudioFormat_MP3:MFAudioFormat_PCM));
            TRY(t->SetUINT32(MF_MT_AUDIO_SAMPLES_PER_SECOND,44100));
            TRY(t->SetUINT32(MF_MT_AUDIO_NUM_CHANNELS,2));
            TRY(t->SetUINT32(MF_MT_AUDIO_AVG_BYTES_PER_SECOND,compressed?_wtoi(argv[2])*125:176400));
            if(compressed){
                TRY(writer->AddStream(t.Get(),&index));
            }else{
                TRY(t->SetUINT32(MF_MT_AUDIO_BLOCK_ALIGNMENT,4));
                TRY(t->SetUINT32(MF_MT_AUDIO_BITS_PER_SAMPLE,16));
                TRY(writer->SetInputMediaType(index,t.Get(),nullptr));
            }
        }
        TRY(writer->BeginWriting());
        LONGLONG pos=0;
        for(;;){
            ComPtr<IMFSample> sample;
            ComPtr<IMFMediaBuffer> buf;
            TRY(MFCreateMemoryBuffer(44100,&buf));
            BYTE *p;
            TRY(buf->Lock(&p,nullptr,nullptr));
            DWORD n=(DWORD)fread(p,1,44100,stdin);
            TRY(buf->Unlock());
            if(!n)break;
            TRY(buf->SetCurrentLength(n));
            TRY(MFCreateSample(&sample));
            TRY(sample->AddBuffer(buf.Get()));
            TRY(sample->SetSampleTime(pos*10000000/176400));
            TRY(sample->SetSampleDuration(n*10000000LL/176400));
            TRY(writer->WriteSample(index,sample.Get()));
            pos+=n;
        }
        TRY(writer->Finalize());
    }
    MFShutdown();
    CoUninitialize();
}
