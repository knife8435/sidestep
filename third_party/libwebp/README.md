# WebP decoder for Windows x64

Sidestep uses libwebp 1.6.0 for still WebP images and individual frames of animated WebP pets. These x64 binaries come from [MSYS2’s MinGW64 package](https://packages.msys2.org/packages/mingw-w64-x86_64-libwebp). See the [upstream source](https://chromium.googlesource.com/webm/libwebp/+/v1.6.0/) and [license notice](LibWebP-LICENSE.txt).

The [1.6.0-1 package archive](https://repo.msys2.org/mingw/mingw64/mingw-w64-x86_64-libwebp-1.6.0-1-any.pkg.tar.zst) has SHA-256 `360b1690d41eb497dfe50526460a2424600a6a806cbb76c5b0fec9f14623ac59`. The DLLs are unchanged copies from `mingw64/bin/`. The license is `mingw64/share/licenses/libwebp/COPYING`.

[The decoder](../../src/sprites/webp.rs) embeds both files at compile time. When it needs WebP, it extracts the pair into a temporary directory and loads the decoder from there. Keep both files in the source tree. Packaging embeds the [license notice](LibWebP-LICENSE.txt) in the release executables.

| File | SHA-256 |
| --- | --- |
| `libwebp-7.dll` | `c6c21a10f8cfe13270832e64640b82709e1d87b956b5f15af435a6c25acd6bbf` |
| `libsharpyuv-0.dll` | `ab0c9f61dc69b6bcdff1011e215f8d5fd6e5096aba9be3386ab87f217fbbeffe` |

Check the copies from the repository root in PowerShell.

```powershell
Get-FileHash .\third_party\libwebp\*.dll -Algorithm SHA256
```

These hashes identify the files in this tree. When replacing the decoder, check both x64 DLLs together, record their source and version, update the hashes and license notice, and run `cargo test --locked --release`.
