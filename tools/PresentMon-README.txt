PresentMon 2.6.1 CLI (tools/PresentMon.exe)
Source: https://github.com/GameTechDev/PresentMon
License: MIT (full text in tools/PresentMon-LICENSE.txt)
Downloaded from the official GitHub release v2.6.1:
  https://github.com/GameTechDev/PresentMon/releases/tag/v2.6.1
  asset PresentMon-2.6.1-x64.exe (renamed to PresentMon.exe)
SHA-256: 809C339627136CB618B1C702A330045614D90BED42A9A4C74F0D817D8142845A

Used by the optional ETW fallback in the FPS provider
(crates/oled-platform/src/fps.rs). The exe is looked up next to oled-saver.exe
under tools\. PresentMon requires elevation to capture other processes; when
it is not available the app silently falls back to RTSS shared memory / no FPS.
