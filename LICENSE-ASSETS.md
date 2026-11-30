# Nook: name, character and artwork

Nook is built from Coucou's code (MIT, see [LICENSE](LICENSE) and [NOTICE](NOTICE)).
None of Coucou's reserved assets are in this repository: its name, the Mochi
character, its app and menu bar icons, its sounds and its images and videos
belong to Louis Raillé and are not used here.

What Nook ships instead is its own:

- **Gullu**, Nook's buddy, drawn in code (`windows/src/bot/engine.ts`) from
  `design/prototype/nook-buddy.html`, and the app icons drawn from it by
  `windows/scripts/gen-icons.mjs`;
- **the sounds** in `windows/sounds/`, synthesized from plain sine and triangle
  tones by `windows/scripts/make-sounds.mjs`; nothing in them is sampled;
- **the wallpapers** of the screenshot stage, `windows/dev/stage/wallpapers/nook-dark.jpg` and
  `nook-light.jpg`, drawn procedurally by the shader in `windows/dev/stage/wallpaper-gen/` and rendered by
  `windows/scripts/make-wallpaper.mjs`; no photo, render or other picture went into them (the optional
  Windows 11 Bloom wallpaper the stage can show is Microsoft's, stays on the developer's machine and is
  never committed);
- **the installer artwork**, `windows/src-tauri/nsis/header.bmp` and `sidebar.bmp` (the pictures on
  the installer and uninstaller pages), drawn from Gullu and Nook's palette on a canvas by
  `windows/scripts/make-installer-art.mjs`; no photo, render or other picture went into them;
- **the interface icons**, which come from Lucide and Simple Icons under their
  own licences (see [NOTICE](NOTICE)).

The two profile pictures in `windows/src/settings/people/` are the exception: they are
the GitHub avatars of Nook's author and of a contributor, shown in the About section
to credit them. They belong to those people and are not covered by the MIT licence;
a fork should remove them.

Gullu, the icons, the sounds, the wallpapers and the installer artwork are original to Nook and are covered by the
same MIT licence as the code. The name "Nook" and the look of Gullu are the
project's; if you fork Nook to ship your own app, give it your own name and icon.

Nook is not affiliated with or endorsed by Coucou's author or by Anthropic.
