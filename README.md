<div align="center">

# StayLit

**Keep your Windows PC awake, lock it later, and shut it down when you're done.**

Windows x64 · Built with Rust · Single portable EXE

[Download StayLit](https://github.com/AdityaKrishnamurthy/StayLit/releases/latest/download/StayLit.exe) &nbsp;·&nbsp; [Get started](#get-started) &nbsp;·&nbsp; [Timer controls](#timer-controls) &nbsp;·&nbsp; [System tray](#system-tray) &nbsp;·&nbsp; [Build from source](#build-from-source)

</div>

<p align="center">
  <img src="docs/images/staylit-light.png" width="45%" alt="StayLit in light mode with the screen kept on and both timers ready to start">
  &nbsp;
  <img src="docs/images/staylit-dark.png" width="45%" alt="StayLit in dark mode with a 30-minute lock and a two-hour shutdown running together">
</p>

## Get started

Download [StayLit.exe](https://github.com/AdityaKrishnamurthy/StayLit/releases/latest/download/StayLit.exe) and open it. No installation or administrator prompt is needed for normal use. If you cloned this repository or downloaded its ZIP, you can [build the EXE from source](#build-from-source).

**Keep screen on** is enabled on first launch. You can leave it at that. Neither timer starts until you press its start button.

### Lock in 30 minutes and shut down in 2 hours

1. Under **Screen lock**, select **After → 30 min**, then **Start lock**.
2. In the lower menu, choose **Shutdown → After → 2 hr**, then **Start shutdown**.
3. Check that you see **Lock in** and **Time left**. Press **X** to send StayLit to the system tray.

The timers run independently. Locking Windows leaves the shutdown countdown running. Turn off **Keep screen on** if you want the display to go dark while the PC stays awake.

> [!WARNING]
> Save your work before scheduling a shutdown or restart. Windows can force open apps to close.

## Timer controls

Choose **After** for a countdown or **At time** for a specific local time. Use the 24-hour clock and check **Today** or **Tomorrow** before starting. The lower menu also offers **Restart**, **Sleep**, and **Hibernate** where supported.

| To do this | Use this control |
| --- | --- |
| Set an exact delay | Choose a preset, drag the slider, or type hours, minutes, and seconds. The lower timer also accepts total seconds. |
| Change 30 minutes to a full hour | Select **1 hr**, then **Apply changes**. The current countdown continues until you apply the edit. |
| Take a break | **Pause** holds the remaining time. **Resume** continues from that amount. |
| Add five minutes | Choose **Snooze 5 min** in the warning or the tray menu. |
| Stop one timer | Press **Cancel** in its section. |
| Stop everything and keep StayLit open | **Cancel all** clears both timers and turns off **Keep screen on**. |

**Restart timer** starts the countdown over. It only restarts the PC if you selected **Restart** as the power action.

## System tray

**Minimize** and **X** hide the window and keep timers running. Click the tray icon to reopen StayLit, hover to see time remaining, or right-click to adjust timers and toggle **Keep screen on**.

| Blue clock | Amber clock | Teal clock | Pause bars |
| :---: | :---: | :---: | :---: |
| Lock running | Power timer running | Both running | Timers paused |

> [!IMPORTANT]
> **Right-click → Exit** stops both timers, releases the wake request, and quits StayLit. **Exit** and **Cancel all** also abort a pending Windows shutdown or restart, including one started from PowerShell.

## Settings

- **Appearance** — Use the sun or moon icon to choose **System**, **Light**, or **Dark**.
- **Battery protection** — Open the gear icon to change the default **20%** cutoff. When unplugged at or below the cutoff, StayLit lets Windows manage sleep. Scheduled timers remain in place.
- **Notifications** — Get a warning up to one minute before a timer ends. Timers shorter than five seconds skip the warning. A locked screen can hide it.
- **Administrator mode** — If Windows denies a power action, stop both timers and choose **Settings → Restart as administrator**.

StayLit remembers your preferences and selected times in `%LOCALAPPDATA%\StayLit\preferences.ini`. It never starts a saved countdown automatically.

## Common questions

<details>
<summary><strong>Why does a PowerShell shutdown show Pending?</strong></summary>

StayLit checks the Windows System event log for shutdown requests and cancellations. The log can show a pending request without its remaining time. Use the lower **Cancel** button to abort it or **Replace timer** to set a new delay. Detection can lag if Windows delays or skips logging an event.

</details>

<details>
<summary><strong>What if Windows rejects a timer change?</strong></summary>

Windows requires StayLit to cancel the existing shutdown or restart before scheduling another. StayLit retries temporary conflicts. If the replacement fails, it tries to restore the previous deadline and reports the outcome. It cannot restore an external timer whose deadline is unknown.

</details>

<details>
<summary><strong>Will the timers work if I close the lid or stop the app?</strong></summary>

Closing the lid, manually sleeping the PC, or reaching a critical battery level can override wake requests. Windows also controls the lock-screen display timeout.

StayLit must be running for lock, sleep, and hibernate actions. If the PC sleeps, these actions must wait until it wakes. Windows manages scheduled shutdowns and restarts separately, so ending the process in Task Manager can leave them scheduled. Use **Exit** in the tray for a clean stop.

</details>

## Build from source

On 64-bit Windows, install Git, Rust with the MSVC toolchain, Visual Studio Build Tools with **Desktop development with C++**, and the Windows 10 or 11 SDK. Run these commands in PowerShell. If you already have the source, open its folder and skip the first two lines.

```powershell
git clone https://github.com/AdityaKrishnamurthy/StayLit.git
Set-Location StayLit
cargo build --release --locked
```

The portable app is **`target\release\staylit.exe`**. You can copy that file anywhere. StayLit uses Inter when installed and falls back to Segoe UI.

<details>
<summary><strong>Run tests without triggering a real shutdown</strong></summary>

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

The optional Windows UI test needs Python, pywin32, and Pillow. It uses the debug build on a private desktop and simulates power and tray actions.

```powershell
python -m pip install pywin32 Pillow
cargo build --locked
python tests/windows_ui.py
```

Set `STAYLIT_QA_OUTPUT` to an existing directory to save screenshots. The debug window is titled **StayLit - Simulation**. Use the release build for real timers.

</details>
