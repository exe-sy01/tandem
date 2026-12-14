# Tandem for iPhone

A small app that opens Tandem's phone view from your PC. Your phone and PC must be on
the same network.

## On the PC

1. In Tandem, open Settings, then **Phone**.
2. Switch on **Control Tandem from your phone**. The address appears below it, such as
   `http://192.168.1.20:7878`. If Windows asks whether to allow Tandem on private
   networks, allow it.
3. Choose **Show a pairing code** when the phone asks for one.

You can skip the app entirely: open the address in Safari, pair, then choose
Share, then **Add to Home Screen**. It works the same way.

## Building the app

iOS apps can only be built on a Mac, so pick one of these:

- **GitHub Actions (no Mac needed).** Push this folder to a GitHub repository. The
  workflow in `.github/workflows/ios.yml` builds an unsigned `TandemRemote.ipa`. Download it
  from the run's Artifacts.
- **On a Mac.** Run `brew install xcodegen`, then `xcodegen generate` in this folder. Open
  `TandemRemote.xcodeproj`, choose your Apple ID team under Signing, and run it on your phone.

## Installing (sideloading)

Install the `.ipa` with [Sideloadly](https://sideloadly.io) or [AltStore](https://altstore.io)
on Windows, using your Apple ID. With a free Apple ID the app has to be re-signed every 7 days.
A paid developer account lasts a year. iOS 16 and later also need Developer Mode turned on, in
Settings, then Privacy & Security.

The first time it starts, type the address Tandem shows and allow access to the local network.
