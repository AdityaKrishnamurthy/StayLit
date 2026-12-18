# StayLit 2.0

Use `builds\StayLit-2.0.exe` on 64-bit Windows. This standalone executable needs no installer, shortcuts or background service. The interface uses Inter when installed and falls back to Segoe UI. Keep just one version running. Opening a second copy restores the existing window.

## Quick start

To lock after 30 minutes and shut down after two hours, choose **30 min** in Screen lock and press **Start lock**. Choose **Shutdown** in the lower menu, select **2 hr**, and press **Start shutdown**. The two countdowns run independently. Save your work first. Windows can force apps to close on a timed shutdown or restart.

**Minimize** and **X** send StayLit to the system tray. Click the tray icon to reopen the window. Hover to see both countdowns. Right-click for the screen toggle, timer adjustments, pause, resume, snooze, cancellation, settings or exit. A blue clock means lock, amber means power, teal means both, and bars mean paused.

| Control | What happens |
| --- | --- |
| After | Choose a preset, drag a slider or type hours, minutes and seconds. The lower timer also accepts total seconds. |
| At time | Enter a local time using the 24-hour clock. Check Today or Tomorrow before starting. The timer uses the next occurrence and runs once. |
| Apply changes | The current countdown continues until you apply the new selection. A change starts a fresh countdown. For example, select **1 hr** and press **Apply changes** to replace 30 minutes with a full hour. |
| Restart timer | Starts over with the selected duration or time. The action menu determines what the PC does. |
| Pause / Resume | Holds the remaining seconds, then counts down from that amount. Resuming can change the finish time. |
| Snooze 5 min | Adds five minutes to that countdown. Available in the warning and tray menu. |
| Cancel | Cancels the corresponding timer. The lower Cancel button can also abort a pending Windows shutdown started outside StayLit. |
| Cancel all | Cancels lock and power timers, aborts any pending Windows shutdown or restart, turns off Keep screen on and leaves StayLit open. |
| Tray → Exit | Cancels the timers and any pending Windows shutdown or restart, releases wake requests and quits. If Windows refuses cancellation, StayLit reports the problem and stays open. |

## Power and preferences

- **Keep screen on** requests that the display and PC stay awake. If it is off during a countdown, StayLit lets the screen turn off while requesting that the PC remain awake. Windows controls the lock-screen display timeout. Explicit sleep, closing the lid, power policies and critically low battery can override these requests.
- **Screen lock** locks the current Windows session once, even if you are using it. The slider covers 1–60 minutes and then quarter hours through 24 hours. The input fields allow finer control.
- The lower action menu offers **Shutdown**, **Restart**, **Sleep** and **Hibernate**. Sleep and hibernation depend on PC support. Lock, sleep and hibernate require StayLit to keep running. If the PC sleeps, local timers cannot act until it wakes.
- Click the sun or moon for **System**, **Light** or **Dark**. The gear opens settings. Battery protection defaults to **20%**. Set 1–100% or turn it off. At or below the threshold on battery, StayLit releases all wake requests until charging resumes or the battery rises above the threshold. Timers stay scheduled.
- Warnings appear up to one minute before a StayLit timer finishes. For durations under two minutes they appear near halfway. Timers under five seconds have no warning. Turn warnings off in Settings. A locked desktop can hide the warning.
- **Restart as administrator** is optional and only available while idle. Normal launch uses your account's permissions.
- StayLit remembers display preferences, time selections, action and theme in `%LOCALAPPDATA%\StayLit\preferences.ini`. It never starts a saved countdown on launch. Delete this file while StayLit is closed to reset your preferences.

## Windows shutdown behavior

Windows owns timed shutdown and restart requests. StayLit invokes the system copy of `shutdown.exe` directly with a validated duration. Pause and replacement first abort the old Windows request. When replacing, StayLit allows time for the abort to finish, retries temporary conflicts and attempts to restore the previous deadline if the new request fails. Windows has no atomic replacement command. Read the error if a change fails.

StayLit checks the local System event log for requests and cancellations. A shutdown created in PowerShell can show **Pending** without an exact time. The event log does not include its timeout. Cancel or replace it in StayLit. The original delay cannot be recovered if replacing that external request fails. Event detection depends on logging and may be delayed. Force-closing StayLit through Task Manager does not abort Windows shutdowns.

## Build and test

Use Rust for x64 MSVC, Visual Studio C++ Build Tools and a Windows 10 or 11 SDK. In PowerShell, run from the project directory.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
python tests/windows_ui.py
cargo build --locked --release
New-Item -ItemType Directory -Force builds
Copy-Item target\release\staylit.exe builds\StayLit-2.0.exe
```

The optional UI test requires Python, pywin32 and Pillow. It uses a private desktop and a debug build named **StayLit - Simulation**. It simulates power and tray actions, avoids real wake requests and does not save preferences. Set `STAYLIT_QA_OUTPUT` to an existing directory for window captures. Release builds perform real actions. Quit the version you intend to replace before copying over its executable.
