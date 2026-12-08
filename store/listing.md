# Microsoft Store listing: WindFox Studio

Everything to paste into Partner Center, field by field. Partner Center's limits are noted in brackets.

## Submission type

Submit as an **MSI or EXE app** (not MSIX). The installer has to be code-signed first; see "Before you submit" at the end.

| Field | Value |
| --- | --- |
| Product name | WindFox Studio |
| Package URL | `https://github.com/vabxsen/WindFox-Studio/releases/download/v1.0.3/WindFox-Studio-1.0.3-Setup.exe` (use the release whose installer is signed) |
| Architecture | x64 |
| Installer parameters (silent) | `/S` |
| Language | English (United States) |
| Pricing | Free |
| Category | Utilities & tools |
| Privacy policy URL | `https://github.com/vabxsen/WindFox-Studio/blob/main/PRIVACY.md` |
| Website | `https://github.com/vabxsen/WindFox-Studio` |
| Support contact | `https://github.com/vabxsen/WindFox-Studio/issues` |

The installer is the NSIS one from each GitHub release. It installs for all users, so Windows asks for permission during install. Standard NSIS exit codes: `0` success, `1` cancelled by the user, `2` aborted.

## Short description [up to 1,000 characters]

Set up your Windows 11 PC in one go. Pick what you use your PC for, choose from popular apps, and install them all together from their official sources. Then check for missing and outdated drivers with Windows Update.

## Description [up to 10,000 characters]

WindFox Studio sets up a new or freshly reset Windows 11 PC in one go.

Tell it what you use your PC for, such as gaming, work, AI or creative projects, and it suggests popular apps for each. Tick the ones you want and install them all together. You approve one Windows permission prompt for the whole list, and WindFox Studio does the rest: each app downloads and installs silently from its official source, through Windows Package Manager (winget) or the Microsoft Store.

You can watch every app as it goes, with its download size and speed. Cancel any app that's still downloading, or all of them at once. Apps you already have are marked as installed.

WindFox Studio also keeps your drivers current. It finds devices that are missing a driver and the driver updates Windows Update has for your PC, and it creates a System Restore point before installing anything. For graphics cards, it points you to NVIDIA, AMD or Intel's own app for the newest drivers.

It's built to feel like part of Windows 11, with Mica, light and dark mode, and your Windows accent color.

Not sure yet? Turn on Simulate installs in Settings to walk through everything without changing your PC.

WindFox Studio is free and open source (GPL-3.0). It has no ads, no accounts and no tracking.

WindFox Studio is an independent project and isn't affiliated with Microsoft or with the makers of the apps it installs. App names and logos belong to their owners.

## What's new in this version [up to 1,500 characters]

- Live progress for every app, with download size and speed.
- Cancel one app, or all of them, while they download.
- WindFox Studio asks before closing while something is still installing.
- A calmer welcome screen, and smoother search.

## Product features [up to 20, each up to 200 characters]

1. Suggests popular apps for gaming, entertainment, AI, work, utilities, browsers, creative work and development
2. Installs all the apps you pick together, with one Windows permission prompt
3. Downloads every app from its official source, through Windows Package Manager (winget) or the Microsoft Store
4. Shows each app's download size and speed as it installs
5. Cancel one app, or all of them, while they download
6. Marks apps you already have as installed
7. Finds devices with missing drivers and driver updates from Windows Update
8. Creates a System Restore point before installing drivers
9. Points you to NVIDIA, AMD or Intel's own app for the newest graphics drivers
10. Simulate mode walks through everything without changing your PC
11. Looks like Windows 11, with Mica, light and dark mode, and your accent color
12. Free and open source, with no ads, accounts or tracking

## Search terms [up to 7, 30 characters each, 21 words in total]

1. PC setup
2. app installer
3. bulk install
4. winget
5. driver updates
6. new PC
7. install apps

Store policy doesn't allow other companies' product names as search terms, so these stay generic.

## System requirements

| Field | Value |
| --- | --- |
| Minimum OS | Windows 11 |
| Architecture | x64 |
| Additional requirements | An internet connection to download apps and drivers. Administrator permission to install. |

## Copyright and trademark info

© 2026 The WindFox Studio authors. WindFox Studio is free software under the GNU General Public License v3.0. App names and logos belong to their owners.

## Additional license terms

GNU General Public License v3.0: `https://github.com/vabxsen/WindFox-Studio/blob/main/LICENSE`

## Age rating questionnaire (IARC)

Pick the app type **"Utility, productivity, communication or other"**. WindFox Studio has no violence, sexual content, gambling, user chat, user-to-user sharing, location sharing or in-app purchases. Answer "No" to those. Expect a rating of **3+ / Everyone**. Answer every question as it applies when you fill it in.

## Notes for certification [Partner Center: "Notes for certification"]

> WindFox Studio is a front end for Windows Package Manager (winget). It installs only apps from a fixed list built into the app, each from its official winget or Microsoft Store package, and only after the user picks them and approves a Windows permission prompt. Drivers come only from Windows Update, and a System Restore point is created first.
>
> To review without changing the test PC, turn on Settings → Simulate installs: the app then walks through installs and driver updates without running them.
>
> Source code: https://github.com/vabxsen/WindFox-Studio

## Images

- Screenshots: `store/screenshots/` (PNG, 1920 × 1080). Partner Center accepts up to 10; the first four are the most important.
- Store logos: `store/logos/` (PNG, square, 300 × 300 and 1080 × 1080).

## Before you submit

1. **Code-sign the release.** The Store refuses unsigned EXE/MSI installers, and the installer and the app's `.exe` must be signed with a certificate from a certificate authority Microsoft trusts. Once you have one, the GitHub build can sign every release automatically, and the next release (v1.0.4) is the one to submit.
2. **Create a Partner Center account.** Individual accounts are free; choose "Individual" and verify your ID.
3. **Reserve the name** "WindFox Studio" in Partner Center.
4. Fill in the fields above, upload the images, and submit.
