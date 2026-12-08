# Privacy policy

_Last updated: December 8, 2026_

WindFox Studio is a free, open-source app that installs apps and drivers on your Windows PC. This policy explains what it does with your information. In short: **WindFox Studio doesn't collect, send or sell any personal information.** It has no accounts, no ads, no analytics and no tracking.

## What stays on your PC

WindFox Studio keeps two kinds of files, only on your PC:

- **Your settings:** your theme choice, whether Simulate installs is on, whether you've finished the welcome screen, and the categories you picked there (such as Gaming or Work). They're stored in `%APPDATA%\com.windfox.studio`.
- **A log file:** a record of what the app did, such as which apps and drivers you chose to install and whether each install worked. It helps you, or someone you share it with, find out why something failed. It's stored in `%LOCALAPPDATA%\com.windfox.studio\logs` and is never sent anywhere. You can open the folder from **Settings → Logs → Open folder**.

To read the list of installed apps and to check your hardware for missing drivers, WindFox Studio asks Windows on your PC. That information is used on the spot and isn't sent anywhere by the app.

Uninstalling WindFox Studio removes the app. You can delete the two folders above to remove your settings and logs too.

## Services WindFox Studio uses

WindFox Studio doesn't run any servers of its own. To do what you ask, it uses tools built into Windows, which connect to the internet themselves:

- **Windows Package Manager (winget) and the Microsoft Store**, when you install apps. They download each app from Microsoft or from the app's own publisher. See the [Microsoft Privacy Statement](https://privacy.microsoft.com/privacystatement) and each publisher's own privacy policy.
- **Windows Update**, when you check for or install drivers. See the [Microsoft Privacy Statement](https://privacy.microsoft.com/privacystatement).

Some buttons open a web page in your browser, such as a graphics card maker's download page, or a web search for a driver that Windows Update doesn't have. That search includes the device's hardware ID so it finds the right driver. Those websites have their own privacy policies.

## Children

WindFox Studio doesn't knowingly collect information from anyone, including children.

## Changes

If this policy changes, the new version will be posted here with a new date. Earlier versions stay available in this file's [history on GitHub](https://github.com/vabxsen/WindFox-Studio/commits/main/PRIVACY.md).

## Contact

Questions about privacy? [Open an issue on GitHub](https://github.com/vabxsen/WindFox-Studio/issues).
