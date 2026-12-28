# Assets

Everything here is in the public domain (CC0). Credit is not required, but
deserved.

- `textures/` and `props/`, except for the shotgun: [Poly Haven](https://polyhaven.com).
  The file names are the names of the assets there.

- `people/`: [MakeHuman](http://www.makehumancommunity.org), from its
  repository and its `makehuman_system_assets_cc0.zip`. The wounds and the
  stubble are drawn by the script below.

- `sounds/`: recordings from [OpenGameArt](https://opengameart.org), cut by the
  script below, which names every pack and file.

- `fonts/`: [Barlow Condensed](https://github.com/jpt/barlow), under the SIL
  Open Font License, unlike the rest.

The textures are the 1K versions shrunk to 512 pixels. The props are the 1K
glTF versions, converted and reduced with

    blender --background --python assets/source/props.py -- DOWNLOADS assets

The sounds are cut and levelled with

    uv run assets/source/sounds.py DOWNLOADS assets

The people are packed with

    uv run assets/source/people.py MAKEHUMAN PACK assets

Only the head, shoulders and hands of the skins are kept.
