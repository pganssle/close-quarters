# Close Quarters

**The world's best second person shooter.**

The first soldier to walk out of the siege of Veyra had a severed spinal cord.
A medic six hundred miles away walked her home.

For eleven years, the Recovery Corps used the same procedure to bring wounded
soldiers back across the line. A field implant gave the medic control of the
soldier's limbs. A camera on the end of a short boom let the medic watch for
signs of shock.

At dawn today, someone activated every implant in the city. Your entire unit
went down in the warehouse district. By the time you got a connection, half
of them were back on their feet and firing on the rest.

You've got control of one soldier. Your only camera is trained on their face.

Watch their eyes. They'll follow the nearest enemy they can see. Turn until
their eyes narrow and one corner of their mouth lifts. That's your shot.
You'll have to watch their back yourself.

## Campaign

Get Corporal Ren Vale through six missions, from the armoury to the exchange.
The browser remembers which one you have reached. Dying restarts the mission,
while other failures lead back to the last checkpoint.

The [story bible](docs/story-bible.md) and the [mission outlines](docs/campaign.md)
contain spoilers. The missions themselves are data, in
`crates/sim/src/campaign/missions.rs`.

## Multiplayer

Fight your friends or take on bots in Warehouse, Garden and Rooftops.
The entire match runs in the host's browser. There is no game server.
If it feels slow, "Delay and frame rate" in the settings tells whether the
connection or the computer is to blame.

## Phones and tablets

Hold the phone sideways. The left thumb walks and the right one turns, and
there are buttons for the rest. The campaign pauses when you switch apps. A
match that you host stops for everyone, so it is better to host on a computer.

## Run it

    ./build.sh            # optimised build into dist/
    ./build.sh --dev      # much quicker to link, much larger

Then open `dist/index.html`, or put `dist/` on any static web host.

A page opened from disk has no address that works on another computer, so
there the invites and replies are codes to paste rather than links to open.

## Playing together

1. Start a game under Multiplayer and press Esc. Send the invite link to one
   player.
2. They open it and send back their reply link.
3. Open the reply in the browser that runs the game, or paste it there.

The invite then changes, ready for the next player. The match runs in the
host's tab and ends when it is closed.

The reply cannot be avoided without a server: WebRTC needs each side to know
the other's certificate fingerprint before they connect. No STUN server is
used, so players have to be on the same network. Browsers hide local addresses
behind mDNS names, so the network has to pass multicast (guest networks often
do not).

An invite is 67 characters from Chrome and 90 from Firefox, which lists two
addresses. `web/link.js` explains the format.

## Layout

- `crates/sim`: maps, weapons, movement, bots, protocol, and `Host`, which runs
  a match. Knows nothing about browsers.
- `crates/face`: turns events into expressions, and expressions into meshes.
- `crates/client`: draws the face and what is behind it, with Bevy.
- `web/shell.js`: menu, HUD, input, synthesised sound.
- `web/peers.js`, `web/link.js`: connections and links.

Add `?pose=fear` (or calm, pain, joy, aim, fire, left, wrecked, dead) and
`&look=7` to the address to inspect a face.

## Tests

    cargo test -p sim -p face
    node --test tests/*

## Deployment

`.github/workflows/pages.yml` runs the tests on every push to `main`, and then
builds the game and deploys it to GitHub Pages. In the repository's settings,
the source for Pages has to be "GitHub Actions".

## License

The game code is licensed under the [Apache License 2.0](LICENSE).
See the [asset credits](assets/README.md) for artwork sources and terms.
