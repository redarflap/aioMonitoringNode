# Our own bootloader

The bootloader is the small program that starts the node's firmware. `cargo xtask run` flashes `esp32c6.bin` or `esp32s3.bin` from this folder with every node.

**Why not the one inside `espflash`:** it keeps starting a firmware that crashes. Ours has ESP-IDF's rollback turned on. After an update over Wi-Fi, the new firmware must confirm that it works. If it restarts before that, the bootloader starts the old one again. A USB flash counts as confirmed right away.

The bootloader can't be updated over Wi-Fi, so a change here means a USB flash of every node.

## Building it again

Only needed after a change to the settings (`sdkconfig.defaults*`). Built on 2026-12-27 with ESP-IDF 5.3.2. In PowerShell, from the repo's root:

```powershell
$env:IDF_PATH = "$HOME\esp\v5.3.2\esp-idf"
# ESP-IDF's own Python, or it may pick one without its packages.
$env:PATH = "$HOME\.espressif\tools\idf-python\3.11.2;$env:PATH"
$env:IDF_COMPONENT_MANAGER = '0'
. "$env:IDF_PATH\export.ps1"

# Set this only now: export.ps1 overwrites some variables, such as $S.
$aioOut = "$env:TEMP\aio-bootloader"
foreach ($chip in 'esp32c6', 'esp32s3') {
    idf.py -C firmware\bootloader -B "$aioOut\$chip" -D "SDKCONFIG=$aioOut\$chip.sdkconfig" -D "IDF_TARGET=$chip" bootloader
    if ($LASTEXITCODE -ne 0) { break }
    Copy-Item "$aioOut\$chip\bootloader\bootloader.bin" "firmware\bootloader\$chip.bin"
}
```

**Keep the build folder (`-B`) outside the repo, as a full path without a `;`.** CMake splits paths at `;` and empties its build folders. A wrong path once deleted this repo's `.git` that way.

Then run `cargo test -p xtask`, which checks both files.
