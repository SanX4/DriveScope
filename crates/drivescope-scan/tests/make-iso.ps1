param([string]$Source, [string]$Iso, [int]$FileSystems, [string]$Label)
# Builds a small disc image with the image-mastering API built into Windows (no extra tools needed).
# FileSystems: 1 = ISO 9660, 2 = Joliet, 4 = UDF (add them together to combine).
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;
public static class IsoWriter {
  public static void Write(object stream, string path, int blockSize, int totalBlocks) {
    IStream s = (IStream)stream;
    using (FileStream fs = File.Create(path)) {
      byte[] buf = new byte[blockSize];
      IntPtr p = Marshal.AllocHGlobal(4);
      try {
        for (int i = 0; i < totalBlocks; i++) {
          s.Read(buf, blockSize, p);
          int n = Marshal.ReadInt32(p);
          if (n > 0) fs.Write(buf, 0, n);
        }
      } finally { Marshal.FreeHGlobal(p); }
    }
  }
}
'@
$img = New-Object -ComObject IMAPI2FS.MsftFileSystemImage
$img.FileSystemsToCreate = $FileSystems
$img.VolumeName = $Label
$img.Root.AddTree($Source, $false)
$result = $img.CreateResultImage()
[IsoWriter]::Write($result.ImageStream, $Iso, $result.BlockSize, $result.TotalBlocks)
