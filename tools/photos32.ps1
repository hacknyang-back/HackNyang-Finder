# C 로컬 검증 작업본의 새 폴더에만 합성 JPEG를 만든다.
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
$lab=(Resolve-Path lab).Path
if (-not $lab.StartsWith('C:\') -or ([IO.DriveInfo]::new('C')).AvailableFreeSpace -lt 10GB) { throw 'C workspace required' }
$folder=Join-Path $lab ("photos32-"+[guid]::NewGuid())
New-Item -ItemType Directory -Path $folder | Out-Null
# 30,400개 독립 무늬. 19번째 무늬마다 회전한 한 장을 추가한다.
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @"
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
public static class PhotoBatch08 {
    static void Save(Bitmap b, string dir, int i) {
        var path=Path.Combine(dir, i.ToString("00000")+".jpg");
        using(var f=new FileStream(path, FileMode.CreateNew,FileAccess.Write)){
            b.Save(f,ImageFormat.Jpeg);
        }
    }
    public static void Create(string dir){
        var rng=new Random(512788);
        for(int i=0;i<32000;i++){
            using(var b=new Bitmap(128,96)){
                using(var g=Graphics.FromImage(b)){
                    for(int j=0;j<64;j++){
                        int v=rng.Next(10,246);
                        using(var brush=new SolidBrush(Color.FromArgb(v, v, rng.Next(256)))){
                            g.FillRectangle(brush,(j%8)*16,(j/8)*12,16,12);
                        }
                    }
                }
                Save(b,dir,i);
                if(i%20==18){
                    b.RotateFlip(RotateFlipType.Rotate90FlipNone);
                    Save(b,dir,++i);
                }
            }
        }
    }
}
"@
[PhotoBatch08]::Create($folder)
$folder
