# Installation Record — Stream Tube 1.0.2 / Native VOT

Date: 2026-11-29
Repository: `Cutieboy/Stream-Tube-Desktop`
Branch: `feature/native-vot`
Commit: `6456eccf97f1a053348a55f13a319fcee6b5a6a4`
Upstream integrated: `Avaneesh-Inamdar/Stream-Tube-Desktop` `main` at `59fad98695499f17f79081d7250c6b6a15431f63`

## Build artifact

- Command: `cargo build --release --locked`
- Result: PASS
- EXE: `D:\Develop\Stream-Tube-Desktop-integration\target\release\streamtube.exe`
- Size: 43,497,984 bytes
- Build timestamp: 2026-11-29 10:59:53
- SHA-256: `25E8C481AE1B979A349E316C2E8E27253FD44FA0CF0CC53B16A8FD0366BE1BD6`

## Runtime dependencies

- Installed `libmpv-2.dll` preserved; SHA-256 `88504EE5560942A955405E99DFB5971368E4CF851321F36565BF2A667271DB1B` (matches pinned project DLL).
- Existing `vulkan\vulkan-1.dll` preserved.
- No other runtime files were replaced.

## Backup and replacement

- Full pre-update directory backup: `D:\Programs\_Backups\Stream Tube_2026-11-29_1105`
- Old EXE size: 41,865,728 bytes
- Old EXE SHA-256: `9034049CA5D11D82D947BE35D50F10279BF847603801574860440D5F447106BE`
- Replacement: only `D:\Programs\Stream Tube\streamtube.exe`
- Installed EXE SHA-256 after replacement matches the release artifact exactly.
- Uninstaller, license file, libmpv DLL and Vulkan directory were preserved.

## Smoke test

- Launched installed EXE with temporary `STREAMTUBE_DATA_DIR` under the integration worktree.
- Process remained alive for 8 seconds and created only temporary isolated data files.
- Process was then closed; user application data was not used or modified.
- Rechecked installed EXE, pinned libmpv DLL and backup EXE hashes.

## Remaining manual validation

The user must test real video playback and listen to Native VOT with the mixer controls. Automated graph/runtime tests do not prove subjective sound quality or live Yandex playback on the user's account/network.
