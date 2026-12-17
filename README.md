# StayLit

Open `builds\StayLit.exe` on 64-bit Windows. The EXE runs by itself and uses your account's permissions. No installation or shortcuts are required.

- **Minimize** and **X** hide the window in the system tray. Click the sun icon to reopen StayLit. Right-click it for **Open StayLit** or **Exit**. Exit cancels pending Windows shutdowns (including those started in PowerShell), stops the lock timer and releases the wake request. If Windows refuses cancellation, StayLit stays open and shows the error.
- **Keep screen on** starts on. Minimize the window to keep the display and PC awake. Switching it off restores the Windows display timeout. During a countdown, StayLit still requests that the PC stay awake. Closing the lid or manually choosing Sleep can suspend the PC.
- **Lock after** defaults to 30 minutes and starts only when you click **Start lock**. Slide to pick 1–60 minutes or quarter hours up to 24 hours. Moving the slider while active restarts the lock countdown. **Cancel lock** leaves shutdown unchanged. The lock runs once, even if you keep using the PC. Windows controls the display timeout on its lock screen.
- Choose a preset, slide from 1 minute to 24 hours, type hours, minutes and seconds, or enter 1 to 315360000 total seconds. The manual fields support durations longer than 24 hours. **Start timer** runs Windows `shutdown.exe /s /t SECONDS`. Save your work first. A positive timeout forces applications to close at shutdown.
- During a countdown, choose a new duration and click **Apply changes**. The old deadline stays active until then. StayLit aborts the old shutdown and schedules a fresh countdown. If the replacement fails after cancellation, the old timer is cleared.
- **Cancel shutdown** runs `shutdown.exe /a`. It can cancel the pending Windows shutdown even if another program started it.
- Windows owns the scheduled shutdown. Ending StayLit in Task Manager does not cancel it. StayLit checks the local Windows System event log at launch and every three seconds for shutdown requests and cancellations. For an external shutdown, **Pending** indicates a recorded request without a subsequent cancellation or restart. Windows does not include the timeout in this event. Use **Cancel shutdown** to abort it or enter a duration and click **Replace timer**. Detection depends on available events and may be stale if logging is interrupted. A countdown started in StayLit uses a local clock.

## Build

Use x64 Rust MSVC with Visual Studio C++ Build Tools and the Windows 10 or 11 SDK. Run from the project folder in PowerShell.

```powershell
cargo test --locked
cargo build --release --locked
New-Item -ItemType Directory -Force builds
Copy-Item target\release\staylit.exe builds\StayLit.exe
```

Debug builds display “Simulation” and simulate shutdown requests. They use real display wake controls. Release builds invoke the Windows system copy of shutdown.exe. The EXE includes the Windows resources and statically linked C runtime.
