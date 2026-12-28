# Assets

Except for the font, everything here is in the public domain (CC0). That
means that nobody has to be credited, but they all deserve it. The game shows
the same list under "Credits", in `web/index.html`, so change both.

## Sounds

`sounds/`, from [OpenGameArt](https://opengameart.org):

- [The Free Firearm Sound Library](https://opengameart.org/content/the-free-firearm-sound-library) by Ben Jaszczak, Brian Nelson, Kevin Heras and Matthew Nanney
- [100 CC0 SFX](https://opengameart.org/content/100-cc0-sfx) by rubberduck
- [100 CC0 SFX #2](https://opengameart.org/content/100-cc0-sfx-2) by rubberduck
- [25 CC0 bang / firework SFX](https://opengameart.org/content/25-cc0-bang-firework-sfx) by rubberduck
- [40 CC0 water / splash / slime SFX](https://opengameart.org/content/40-cc0-water-splash-slime-sfx) by rubberduck
- [Fantozzi's Footsteps](https://opengameart.org/content/fantozzis-footsteps-grasssand-stone) by Fantozzi, submitted by qubodup
- [Metal footsteps on concrete](https://opengameart.org/content/metal-footsteps-on-concrete) by Thimras
- [Gun reload sounds](https://opengameart.org/content/gun-reload-sounds) by SpringySpringo
- [Wind](https://opengameart.org/content/wind) by IgnasD
- [15 vocal male strain/hurt/pain/jump sounds](https://opengameart.org/content/15-vocal-male-strainhurtpainjump-sounds) by qubodup
- [Grunts of male death and pain](https://opengameart.org/content/grunts-male-death-and-pain) by thebardofblasphemy
- [Do you remember laughter?](https://opengameart.org/content/do-you-remember-laughter) by Supergeek
- [Breathing Tired](https://opengameart.org/content/breathing-tired) by mikeask

## Speech

`speech/`: spoken by a computer, with the voices of [Kokoro](https://huggingface.co/hexgrad/Kokoro-82M)
by hexgrad, which is under the Apache License 2.0.

## Props and textures

`props/` and `textures/`, from [Poly Haven](https://polyhaven.com). The
shotgun is our own.

- [Service Pistol](https://polyhaven.com/a/service_pistol) by Mateusz Sadek
- [Bolt Action Rifle 7.62](https://polyhaven.com/a/bolt_action_rifle_7_62) by Mateusz Sadek
- [Ammo Box](https://polyhaven.com/a/ammo_box) by DanKit
- [Medical Box](https://polyhaven.com/a/medical_box) by Ulan Cabanilla
- [Wooden Crate 02](https://polyhaven.com/a/wooden_crate_02) by James Ray Cock and Jurita Burger
- [Hanging Industrial Lamp](https://polyhaven.com/a/hanging_industrial_lamp) by Kuutti Siitonen
- [Aerial Grass Rock](https://polyhaven.com/a/aerial_grass_rock) by Rob Tuytel
- [Metal Plate 02](https://polyhaven.com/a/metal_plate_02) by Rob Tuytel
- [Red Brick 03](https://polyhaven.com/a/red_brick_03) by Rob Tuytel
- [Mossy Stone Wall](https://polyhaven.com/a/mossy_stone_wall) by Amal Kumar
- [Concrete Floor Worn 001](https://polyhaven.com/a/concrete_floor_worn_001) by Dimitrios Savva and Rico Cilliers
- [Concrete Wall 008](https://polyhaven.com/a/concrete_wall_008) by Dario Barresi and Charlotte Baglioni
- [Corrugated Iron 02](https://polyhaven.com/a/corrugated_iron_02) by Jenelle van Heerden and Sergej Majboroda

## People

`people/`, from [MakeHuman](http://www.makehumancommunity.org) and its
`makehuman_system_assets_cc0.zip`, by Data Collection AB, Joel Palmius and Jonas Hauquier.
The wounds and the stubble are drawn by the script below.

## Font

`fonts/`: [Barlow Condensed](https://github.com/jpt/barlow) by Jeremy Tribby,
under the [SIL Open Font License](fonts/OFL.txt).

## How they were made

The textures are the 1K versions shrunk to 512 pixels. The props are the 1K
glTF versions, converted and reduced with

    blender --background --python assets/source/props.py -- DOWNLOADS assets

The sounds are cut and levelled with

    uv run assets/source/sounds.py DOWNLOADS assets

The lines of the campaign are spoken with

    uv run assets/source/speech.py MODEL crates/sim/src/campaign/missions.rs assets

Run it again whenever a line changes. `node --test tests/*` tells if one is
missing.

The people are packed with

    uv run assets/source/people.py MAKEHUMAN PACK assets

The facial shapes in `people.bin` use MakeHuman commit
`a8bc2d54ff0ac92e78ff71431b1023eda42bf482`. A sparse checkout needs the
`eyes` and `eyebrows` target directories as well as the head, cheek, chin,
nose and mouth targets. The packer combines each profile into one morph.
Keep the order of the profiles, noses and lips in sync with the avatar
designer in `crates/face/src/look.rs`.

Only the head, shoulders and hands of the skins are kept.
