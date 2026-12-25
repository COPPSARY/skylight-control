# Security

Please do not open a public issue for a security problem. Report it privately instead: on GitHub,
open the "Security" tab of this repository and choose "Report a vulnerability".

Say what you did, what happened, and which version, laptop and system you use. Leave out serial numbers.

Only the latest release gets fixes.

Of most interest are ways to:

- change the hardware without the user's click, or past the limits of the firmware
- skip a question before something that can close apps, needs a restart or stops a service
- make the app take an update that was not signed with the project's key
- run code through the installer, a downloaded driver or an accessory
- get administrator rights through the helper that stops and starts services
- let another program on the computer give commands it should not

The setup is not signed for Windows. That is known. Each release lists its SHA-256.
