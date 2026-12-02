![VoiceMaster](screenshot.png)

Real-time voice shaping app for Windows.
Stack: zero-dep pure Rust DSP engine (audio I/O via cpal), Tauri + React UI.

You can tweak pitch, formants, 4-band EQ (chest, mud, presence, air), warmth saturation, noise gate, de-esser, compressor, and output limiter.

Needs VB-Cable. Route VoiceMaster into `CABLE Input`, then pick `CABLE Output` as your mic in Discord, OBS, or games.

Made for streamers, multiplayer gamers, podcasters, or anyone on a cheap USB mic who wants a cleaner voice without setting up a full DAW.

There's just one built-in preset ("Clean Voice") out of the box. Dial it in by ear for your own mic (don't crank the sliders too hard if you want it to sound natural).

Supports Russian and English.

To run from source: install Rust and Node.js, run `npm install`, then `npm run tauri dev` (or `npm run tauri build` for a standalone `.exe`).
