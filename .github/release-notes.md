**Windows:** download `GEX.zip`, unzip it and run `GEX.exe`. It's one file with no installer; the docs and templates are built in. GEX updates itself when it starts (Settings → Updates).

New in 0.9.21:
- VIEW_SIZE: a script can ask how much of the game shows in the window. A game that shows more on longer phones and wider windows (scale mode expand) can put its own things at the screen's edges, and tell which of them each finger is on.

New in 0.9.20:
- Fixes a Windows crash before the project library opened in 0.9.18 and 0.9.19. If GEX cannot open to update itself, download GEX.zip and extract both programs into your GEX folder with GEX closed.

New in 0.9.19:
- GRID_STEPS: how many steps every cell of a grid kept in a table is from one of them, for enemies that find their way to you in games that keep their level in a table. It's far quicker than a script doing the same.
- `idle_fps` (a still picture is drawn less often) also works with sprite shaders that don't use the time, and with those that move in steps and say how often in a comment: `// steps_per_second: 12`. Before, any sprite shader on the screen kept a game drawing at full speed.

New in 0.9.18:
- The first sounds after a game opens can be heard on laptops whose speakers sleep until there is something to play: a signal too low to hear wakes them as the game opens (Windows).
- A game's log says when the sound device opened, when the first sound came, and if the device stopped working.

New in 0.9.17:
- Sounds are heard from the start: the sound device opens as the game starts, not at the first sound (that stopped the game for most of a second, and the first sounds weren't heard).
- Scripts run about a tenth faster everywhere, and faster again on Windows. Games with many scripts start sooner on Windows.
- A game's log says how long its first picture took.

New in 0.9.16:
Games with many scripts start faster and their scripts run faster. Nothing else changes. Export games again to get it.
- Loading a game's scripts takes about a quarter of the work it did. In a game with 60 script files that IMPORT each other, that was most of the wait before the first frame.
- Scripts that read many names and tables, or put text together, do about a fifth less work.

New in 0.9.15:
Fixes for exported games, found by exporting test games that use every object, setting and command. Export games again to get them.
- A picture bigger than the graphics card can hold (8192 pixels on many computers, browsers and phones) is made smaller to fit. It used to end the whole game, on every system.
- Things made from a START task run their scripts on Windows, Linux and Android even when that kind of thing wasn't used before. They stopped with messages like "TIMER isn't a command .jlb knows". A finished task also no longer risks a crash later on.
- Web games: after you export and upload a game again, players get the new one straight away. Browsers could go on playing the old one, or put old and new files together, which crashed. Players who already have a web app from an older GEX are moved to the new one by themselves.
- Two web apps on the same site no longer remove each other's offline copy.
- Earlier exports in a project's own export folder never end up inside a new export.

New in 0.9.14:
- Games that make and destroy many objects with scripts no longer use more and more memory. The same went for games that change blueprints often.
- A sprite's frame, or a part of a picture, no longer shows a thin line of the picture beside it at some places on screen.

New in 0.9.13:
Fixes for exported games, from testing every kind of export. Export web and Linux games again to get them.
- Web games work in browsers with WebGPU, such as Chrome and Edge on most computers. They stopped at once there with a message about "gex shaders". Projects opened in the browser editor had the same problem.
- A game's window opens clear of the Windows taskbar. On smaller or zoomed-in screens the bottom of the game was under it.
- Phones and tablets: when a finger lifts, the mouse stays where it was. It jumped to the top left corner, so letting go of a slider made in a script set it to 0, and a very quick tap could land in the wrong place. The same went for a mouse leaving a game's window.
- Linux: when the computer's sound system restarts, the game's sound and music come back by themselves. Before, sound stayed off until the game was started again, and the game used a whole processor core meanwhile.
- Linux: a game's .deb also installs what a bare system needs to open a window.

New in 0.9.12:
Autotiling: a TileMap2D's tiles can pick themselves by what's around them, so edges and corners come out right as you paint.
- Under Tiles in Properties, Autotile is Off (as before), Simple (one type of tile that looks at its 4 sides) or Complex.
- Complex has as many types as you like, such as walls, grass and sand. Each looks at 4 or 8 sides (8 has tiles for inner corners), and you choose what it does where it touches each other type: an edge, no edge, or tiles of its own, like grass running into sand.
- Setting up a type: every case is a small picture. Click one, then its tile. A tileset laid out the usual way is set up with one click (Fill from a block). Cases without a tile use the nearest one.
- Paint, Box, Fill, erase and Pick work with types, and the tiles around follow.
- Solid tiles, ramps and one way tiles take a type's name, like wall.
- Scripts: SET_TERRAIN changes a cell's type while playing (NULL digs it out), TERRAIN says which type a cell is.

New in 0.9.11:
A big round of bug fixes from a search through all of GEX.
Your work:
- Closing GEX with unsaved changes asks first: Save, Don't save or Cancel.
- Ctrl+W closes the tab the way its cross does, saving what was changed. It used to throw the changes away.
- Deleting right after placing a blueprint, picture, sound or model only deletes what you placed, not the object selected before it.
- Two blueprints can't be put inside each other any more (even through a third), which left neither able to open.
- Previewing a clip in the Timeline puts the blueprint back afterwards.
- Two crashes are gone: right-clicking a Timeline track after switching clips, and saving the root as a blueprint.
Editor:
- Blueprints placed one after another go side by side, not inside each other. Make local only unlinks the one you picked.
- You can type more than one group. Objects side by side always get names of their own. Dragging in the Hierarchy keeps an object's angle when it has an origin rotation. Undo does nothing while a game is playing.
- Renaming a file also fixes clips, 'single quoted' text and the project's main blueprint and icon. Undoing "convert to JLB" brings the sheet back, and converting works for sheets that aren't in a folder.
- Saving a picture keeps animations like 0,2,0,3 as they were.
- Lights, cameras, empty objects, bodies and colliders can be clicked in the 3D view.
- Timeline: right-click works on any key, changes to clips can be undone, and renaming a clip keeps its Autoplay.
- Breakpoints stay on their line of code when lines are added above. Add event lists the events that were missing (clicked, mouse over, clip end, video end and more).
Games:
- MOVE in on_step goes the same distance at every frame rate, and several MOVEs in one step add up. If you raised a speed to make up for this, lower it again.
- CHANGE_BLUEPRINT: the music, VOLUME and held keys carry over, a fade arrives even with TIME_SCALE(0), and a mistyped name is reported once instead of leaving a black screen. TIME_SCALE and PAUSE go back to normal in the new blueprint.
- Paused objects get no clicks, and tasks (START, WAIT) of while_paused objects go on. What a task PRINTs shows at once, not with the next event.
- RAYCAST works in on_create. Give TRUE as its last input to make it stop at Collider2Ds and Collider3Ds too.
- 3D colliders that are turned are their real size. ANIMATE called every frame no longer restarts a finished animation, and a negative animation speed plays backwards and ends.
- What's drawn into a canvas in on_create stays, pictures still loading are drawn once they're ready, and opacity counts once. Outlines take alpha, scale and rotation.
- neoScript rows can change the sheet's own variables, and COLLIDING works as a condition.
- While playing: a script that failed to load comes back once it's fixed, saving a script also updates the ones that IMPORT it, and new $variables start at 0. A Sound's pitch can change while it plays.
- 3D SHAKE follows the camera, the lights nearest the camera are used when there are more than the limit, and objects spawned with NET_SPAWN while still joining are shared.

New in 0.9.10:
Fixes for games exported to Linux, the web and Android. Export your game again to get them.
- Linux: a game could be made with an old copy of the player left in a "players" folder next to GEX, and then stop with "TOUCHES isn't a command .jlb knows" or similar. GEX now only uses the player of its own version, on every system.
- Linux: games now start on older systems too (Ubuntu 20.04, Debian 11, Mint 20 and newer). Before, they needed one from 2024.
- Web: scripts that IMPORT or LOAD other files work (the game was a black screen), and so do EXISTS, tasks (START, WAIT, AWAIT) and functions that call themselves many times.
- Web: what a game PRINTs and its script errors show in the browser's console (F12), and a game that stops says so on the page.
- Linux, web and Android: a file is found even when its name is written with different capitals than the file has, as on Windows.
- Android: games can use the internet (multiplayer and score boards couldn't), Google Play takes the .aab again (it wants Android 16 as the target now), and an updated game always gets its new files.
- The browser editor can export games again.

New in 0.9.9:
- A game no longer flashes its blueprint as saved before its scripts start. The window shows only the background until the game's first frame is ready, so a start screen made in on_create is the first thing you see (in exported games and with Play in the editor).

New in 0.9.8:
- Android games hide the phone's status bar and back/home buttons while they run (swipe from the edge to see them for a moment), and keep clear of the camera hole or notch, which shows as a black strip.

New in 0.9.7:
- Sprite shaders can see what's under them: screen_texture(uv) reads the picture drawn so far, and screen_uv_here() says where the pixel is on the screen. That makes heat haze over fire, water ripples, glass and lenses possible. See SHADERS.md for a heat haze example. Nothing changes for games that don't use it, and drawing costs one extra copy of the screen per frame only while such a sprite is on screen.

New in 0.9.6:
- Games can run cooler: the new idle_fps setting (Project settings → Picture) draws a still picture less often. A turn-based game spends most of its time showing the same screen, and GEX was drawing it as often as the screen refreshes (165 times a second on many laptops). With idle_fps at 30, a screen where nothing moves and nothing is pressed is drawn 30 times a second, and any key, click, gamepad press or movement brings the full rate back at once. In a test this cut the game's CPU use by about two thirds. It's off (0) unless a project turns it on. It works in Build, in exported games and with Play in the editor.
- Gamepad presses quicker than one frame are no longer missed.
- The Export window no longer offers macOS or iOS.

New in 0.9.5:
- Games can read the date and time: DATE() gives the year, month, day, hour, minute, second and weekday in UTC, and DATE(TRUE) gives them in the player's own time zone, along with how far that zone is from UTC (offset, in minutes) and its name (zone, like "America/Chicago"). Good for daily challenges and clocks.
- PLATFORM() says what the game runs on ("windows", "linux", "mac", "web", "android" or "ios"), LANGUAGE() gives the player's language and region (like "en-US"), and GEX_VERSION() gives the GEX version.

New in 0.9.4:
- GEX no longer crashes when the graphics card stops for a moment (its driver restarts). The editor saves your changes and opens again with the same project, and a game's window opens again by itself. If the card keeps stopping, GEX says so and suggests updating the graphics driver. A crash now shows one message, not two.
- Games can see every key: punctuation by the character it types or by name ("." or "period", "?" or "question"), the numpad, left and right Shift/Ctrl/Alt, Caps Lock, media keys, F13 and up. KEY_DOWN("any") is true while anything is held, and KEYS_DOWN() and KEYS_PRESSED() list what's held or just pressed (for "press a key" screens and key rebinding).
- The mouse's back and forward buttons ("mouse_back", "mouse_forward"), sideways wheel (MOUSE_WHEEL_X), and the gamepad's home button ("pad_home"). Shift or Ctrl with the wheel no longer reads as 0.
- Playing in the editor sees touch screens (TOUCHES), and Ctrl+C, Ctrl+X and Ctrl+V still count as c, x and v.
- A function in one script no longer turns into a GEX command of the same name when another script that IMPORTs it calls it (for example your own play()).

New in 0.9.3:
- Collider shapes: a Collider2D can be a box, circle, capsule or polygon (Collider3D adds capsule and cylinder). Touches, clicks, POINT_ON and OBJECTS_IN follow the real shape, and the collider outlines show circles, capsules, polygons, spheres and cylinders (Body2D and Body3D too). Box stays the default.
- Polygon colliders' points can be typed in Properties or dragged in the view: drag a corner to move it, drag the dot in an edge's middle to add a corner, double-click a corner to remove it.
- Scripts' own names may use capitals (Score, MAX_SPEED, addPoints, $Speed). ALL CAPS commands stay commands, and a built-in written in mixed case gets a "did you mean PRINT?" hint. GEX now writes `def` in small letters in new scripts and Add event.
- Mouse events from children, if you ask for them: on_mouse_enter(part), on_mouse_leave(part) and on_clicked/on_click_held/on_click_released(button, part) also run for the object's script-less 2D children, once per child, with part set to the child's name. Handlers without part work as before.
- Faster games: busy scenes run much faster, up to 13 times on still worlds with tens of thousands of sprites, about 3 times with many events or colliders, twice as fast spawning, and about 1.7 times with many sprites, physics bodies or 3D objects. Games behave exactly as before.

New in 0.9.2:
- Updates no longer get stuck when the internet connection drops mid-download: GEX notices a stalled download within half a minute, carries on from where it stopped, and if it still fails it tries again 10 minutes later (it used to wait 15 minutes, then 6 hours).
- When GEX can't reach GitHub at all, it says so and why (for example "couldn't reach GitHub (Failed to connect...)") instead of "GitHub said 0". Calls to GitHub that stall are given up on too, instead of waiting for ever.

New in 0.9.1:
- GEX in your browser: the same editor, with every feature of the Windows one, at ogb2.net/gex.html. Projects are kept in the browser; import or download them as a .zip, open real folders in Chrome or Edge, play, build, export to every platform, and keep projects on GitHub.
- Work together and Play together now go through GEX's own relay, so they work from anywhere and in the browser, with no ports, IP addresses or firewall settings. A browser can host too.
- GEX itself is now released for Windows (and the web). Games still export to Windows, Linux, macOS, web, Android and iPhone/iPad.
- Blueprint view: drag on empty space to box select (Ctrl adds), F shows the selected objects, and a Local switch makes the Move and Rotate handles follow the object's own axes.
- Properties: a change goes to every selected object that has it (one undo step), and while a game plays you can change positions, rotation, scale, Visible and properties in the running game.
- Hierarchy: drag a row onto another's top or bottom edge to reorder, a Filter box, Shift+click to select a range, and eye/lock switches (hide while editing, or make an object unclickable in the view).
- Tiles: Box, Fill and Pick tools beside the Pen (Alt+click picks), painting left of and above a map's origin, and ramp tiles (ramps_up / ramps_down). The Pen now paints every cell a quick stroke crosses.
- Physics: one-way platforms (Body2D one_way, TileMap2D one_way_tiles) and joints for Body2D and Body3D (hinge, ball, spring, rope, weld).
- Input: each gamepad has its own buttons and sticks (pad1_a, AXIS("pad2_left_x")), pads work in web games, on iPhone/iPad and on Android, TOUCHES() gives every finger on the screen, and arrow keys or a pad can move between Buttons, Checkboxes and Sliders (Display → ui_navigation).
- Drawing: Y-sort (an Object2D with y_sort draws what's lower on the screen on top), and an Anchored switch that sticks a UI object to its window edge on wide windows and phones.
- Sound: VOLUME reaches sounds already playing and the music; SOUND_VOLUME changes one sound's own volume.
- Timeline: event tracks whose keys run on_<name>() as the clip passes them.
- Scripts: an error skips only the event it happens in, and the script carries on; the same error is shown once.
- Appearance: a theme editor with search, Find by clicking, follow the system's light or dark, shift every color, a readability check, panel colors, text sizes and code line spacing, and themes copied and pasted as text.
- Label width is a normal property; Cut/Copy/Paste show your system's keys; a Box select option in GEX settings.
- Fixes: the Blueprint list no longer draws over the Properties tabs when squeezed; Tileset and Clips lists offer only pictures and clips; messages keep file names as written; turned bodies land on one-way platforms properly; an error whose text changes each frame is shown once; the tile Box tool no longer paints a stray box after letting go outside the view; the origin picker of a tile map covers cells left of and above its origin.

New in 0.9.0:
- While a game plays in the editor, Assets → Data shows every GLOBAL variable's value as it is now (the ones from Data first, then the ones scripts made), read-only, the way Properties shows a selected object.
- Code folding in the script editor: hover the line numbers and click the arrow beside a block in { }, [ ] or ( ) to fold it to one line (a "⋯" shows where; click it to open it again). GEX remembers which blocks are folded for each script, even after closing it.
- Tab with several lines selected indents them all; Shift+Tab takes one step off each (or off the line you're on).
- Pause and Next frame while playing: two small buttons beside Stop (F7, Shift+F7).
- Pick an asset from a list: fields for pictures, sounds, fonts, shaders and other files have a "…" button listing the project's files that fit (you can still type a path or drop a file from Assets).
- Add event: Enter adds the key or custom event typed in the box.
- Every dialog looks and works the same: Enter presses the main button (never for deleting), Esc or a click outside cancels.
- Ctrl+Z and Ctrl+Y now undo and redo in settings pages and Data too, when that's what you changed last (they have no Undo buttons of their own any more).
- Small text is a little bigger and easier to read; shortcut hints in tips show your own keys if you've changed them; counts read "1 error", "3 errors"; Help has GEX Docs and JLB Docs; Export is the main button in its window.
- Under the hood: the biggest source files are split up and GEX now has a look-and-speed check run before each release. It looks, behaves and runs the same as before.

New in 0.8.18:
- Instances follow their blueprint: change the player blueprint's scale (or anything else) and every instance of it changes, except what was set on that instance itself. What's set on an instance has a reset button (an undo arrow) beside it in Properties that puts the blueprint's value back. Blueprints saved before kept each instance's whole transform, so the parts that differ from the blueprint stay as set, with the reset button.
- Google Play Games on Android: with a Play Games project ID in the project's Online settings, an Android export signs the player in as the game starts, and ACHIEVE and POST_SCORE go to the achievements and leaderboards made in the Play Console. (Google's Play Games library comes with the Android player, under the Android SDK License.)
- The script editor points out a function giving a value to one of the script's own variables without GLOBAL: that makes a new variable just for the function, and the script's own one never changes.

New in 0.8.17:
- Tutorials inside GEX, in place of the written ones: on the start screen (Learn GEX) and in the new Help menu. Each opens GEX on a project made for it, with a box for every step joined by a line to the part of GEX it's about; do what a box asks and it moves on by itself. 1, The basics (about 5 minutes, then back to the start screen); 2, Your first script (a ball that picks up coins; kept as a project of yours at the end); 3, Going further (blueprints placed many times, objects talking to each other, timers, the origin, solid vs colliders, data that lasts).
- Add event stays open while you type a Custom event's name (clicking into the name box used to close it).
- New command SET_PICTURE(object, file): gives a Sprite2D another picture the way the editor does, with the picture's own size (one frame of it) and the origin from its sprite settings, so pictures of different sizes each sit where they should. (SET of `texture` only swaps the picture.)

New in 0.8.16:
- Sprite editor: the Slice tool (C, as in Aseprite). Drag a box to make a slice: a named part of the picture. Click one to pick it; drag to move it or its corner to size it; above the canvas are its name, nine-slice edges and origin; Delete takes it away. Slices are kept in .aseprite files as Aseprite's own, and for other pictures in their .sprite settings.
- A Sprite2D's new Part shows one slice of its picture instead of all of it (in a sheet of frames, that part of the frame it's on), so one picture can hold many sprites, and a slice with nine-slice edges makes a panel that stretches cleanly. Picking a part in the Inspector sizes the sprite to it.
- Sprite editor: tilemap layers (Layer → New tilemap layer, or convert one). Draw on them like any layer and the tiles follow (Auto, or Manual to change a tile everywhere it's used), or switch to Tiles (Shift+Tab) to place whole tiles from the Tiles panel under the palette with the pencil, eraser, bucket and eyedropper. Kept in .aseprite files as Aseprite's tilemaps. File → Use this tilemap layer on the selected TileMap2D saves its tiles as a tileset and gives the map the layer's tiles.
- .aseprite files with tilemap layers open properly (their tilemap layers used to be left out).
- Canvas size moved to Ctrl+Alt+C (C is the Slice tool, as in Aseprite).

New in 0.8.15:
- Autosave: open blueprints, scripts and other text files are saved by themselves every 2 minutes (GEX settings → Editor → Autosave: off, 30 seconds up to 10 minutes). Not while a game is playing.
- Backups: before GEX writes over a blueprint or a script, the version on disk is kept (the last 30 of each, in GEX's own folder, never in the project). Right-click the file in Assets → Earlier versions to put one back.
- GEX's log and crash reports inside GEX: File → GEX log and crash reports (or GEX settings → Log). If GEX closed unexpectedly last time, a bar at the top says so and shows the report.
- COLLIDING is much quicker with many objects: a scene of 1500 scripted objects that each ask it every frame went from about 770 ms a frame to under 40.
- Turned tile maps' solid tiles turn with them (they were checked as if the map weren't turned).
- Collider outlines in 3D while playing, and solid Mesh3Ds and Sprite3Ds outlined too (the Colliders switch).
- The blueprint format is fixed from here: every blueprint saved by any earlier GEX keeps opening, and one saved by a newer GEX says so instead of opening wrong.

New in 0.8.14:
- Clickable: every 2D object with an area (Sprite2D, Label2D, Canvas2D, TileMap2D, Collider2D, Body2D) and Button has a Clickable switch, and it alone decides whether mouse events reach it. Being hidden no longer stops them. Canvases and tile maps (on their tiles) now get mouse events too, and OBJECTS_AT / OBJECTS_IN / POINT_ON find hidden things and canvases.
- One switch, one job, everywhere:
  - Lit (2D) only decides lighting. Unlit sprites used to be drawn on top of every lit one whatever their layer; now each sprite is lit as it's drawn, so layers hold.
  - Visible only decides drawing: hidden particles keep emitting (Emitting decides that).
  - Particles3D: Glow only makes them glow (bloom); the new Lit switch decides whether lights and shade touch them (before, they always ignored lights).
  - Mesh3D's Collision switch is shown as Solid, like every other object's.

New in 0.8.13:
- Fixed: hidden things stopped colliding. A solid sprite or canvas, a Collider2D/3D or a body that's hidden (or inside something hidden) is still solid and still touched (COLLIDING, on_collide...). Their outlines show with Colliders on, hidden or not.
- Fixed: on a TileMap2D whose origin isn't 0,0, painting tiles in the blueprint view, TILE_AT and FIND_PATH were off by the origin (tiles landed beside the mouse).
- Solid tile maps are quicker to check each frame (big maps no longer copy all their tiles every frame).

New in 0.8.12:
- KDE's Oxygen icons: pick them for GEX itself (GEX settings → Appearance → Icons: Silk or Oxygen), and choose any of them as an object's or blueprint's icon (the icon picker has Silk and Oxygen).
- Object types: a blueprint's root has an **Object type** switch (any blueprint but the main one). Switched on, the blueprint is offered in + Object, in a column of its own, instead of + Instance.
- Solid on more objects: Canvas2D (a wall its size, box or circle) and Sprite3D (a thin wall), as well as Sprite2D, TileMap2D and Mesh3D (collision).
- The colour colliders are outlined in can be picked (the colour button beside Colliders in the view's toolbar); it's used in the editor and while playing.
- 3D rotations are shown as yaw, pitch and roll; "Origin turn" is now "Origin Rotation".
- Fixed: undo and redo after moving objects in the blueprint view. Two moves close together were one step, and clicking an object (without moving it) made an empty step and lost redo.

New in 0.8.11:
- The node shader editor looks like the rest of GEX: glass panels, the blueprint view's background and grid, boxes drawn like GEX's windows in the theme's colours, a box list like the hierarchy (click a box, or drag it onto the canvas), and a tidier Preview panel with its mesh and picture choices in its header.
- Double-clicking a picture in the asset browser opens it in the Sprite editor, in its own tab.
- Script coloring fixed for the whole language: 'single-quoted' text (with its \n \t codes shown), "double-quoted" text over several lines and with backslashes in it (C:\games\), 0x and 2.5e1 numbers, TRUE/FALSE/NULL, function names, and built-ins written in small letters (unless the script uses that name itself, as GEX does when it runs).
- 26 code color schemes, apart from GEX's theme: Monokai, Dracula, One Dark/Light, VS Code Dark+/Light+, GitHub Dark/Light, Solarized Dark/Light, Nord, Gruvbox Dark/Light, Tokyo Night, Catppuccin Mocha/Latte, Night Owl, Material Palenight, Ayu Dark/Light, Tomorrow Night, Cobalt2, Everforest, Rosé Pine, Kanagawa and Xcode Light (GEX settings → Appearance → Code).
- Fixed: GEX (and exported games) could crash when closed on computers using OpenGL (Windows: "The handle is invalid").

New in 0.8.10:
- Node shaders in 3D: a 3D material's Output also takes emission (light of its own) and normal (for the lighting), and there are new 3D boxes: Camera, Fresnel (rims), Noise 3D, Triplanar (no UVs needed) and Bump (a height made into a raised look).
- The node shader editor has a live preview in its corner: a lit sphere, cube or plane for 3D (drag to turn), or a picture for 2D.
- Sprite editor: polygonal lasso (Shift+Q), curve (Shift+L: drag a line, then drag to bend it), polygon (Shift+D), blur and jumble (R, again for jumble) and text (T); Aseprite's inks (Simple, Alpha compositing, Copy alpha+color, Lock alpha, Shading); round or square brushes.
- Fixed: the script editor marked small-letter built-ins (def, print...) as mistakes in .jlb files.
- Fixed: deleting a frame from the timeline's button could crash the Sprite editor.
- Fixed: undo after resizing or scaling the sprite, then using a lasso or wand selection, could crash; a selection made at another size is now dropped.
- Fixed: frames' own times (from Aseprite files) now move, copy and delete with their frames, and a tag ending on a deleted frame ends one sooner instead of growing onto the next.
- Fixed: Adjust colors changed the wrong frame if another was picked while it was open, and ignored a shaped selection.
- Fixed: a sprite with tags opened at 8 fps instead of the speed it was saved at.
- Fixed: in the node shader editor, typing a number into one input reset earlier inputs (like uv) to zero.
- Fixed: a score that isn't a number (POST_SCORE) could wipe the saved achievements; a huge SET_TILE cell no longer eats all memory.
- Faster: the blueprint view no longer copies a running game's whole picture every frame, the objects list no longer copies the blueprint every frame, the Sprite editor no longer copies its whole picture every frame, and 3D cubes and meshes do less work each frame.
- The docs say small-letter commands work.

New in 0.8.9:
- Origin, done right: the origin is a point of the object's own picture or box, measured from its top-left, and that point sits at the object's position. The object turns and scales around it, its move, turn and scale handles and script wires sit on it, and its children are placed from it (a 10×10 sprite with origin 5, 5 at 0, 0 is centered on its parent). The Centered switch and pivot are gone: new sprites start with the origin in the middle, and resizing keeps it in its place. Blueprints from earlier versions are converted as they open, so nothing moves.
- Origin turn: children are placed turned by it, while the object's own drawing stays as it is.
- A nine-point picker beside the Origin fields (point at it) puts the origin on a corner, an edge or the middle.
- The toolbar's Object / Origin switch: in Origin, Move and Rotate move and turn the origin itself (the drawing stays, children follow).
- Scripts: built-in commands work in small letters too (print, if, move...); your own names still win. Pointing at a built-in shows its documentation, and the script editor suggests command names as you type: Tab puts the name in (only the name), and its inputs show as a hint.
- Drag a script from Assets into an open script: it adds IMPORT "res://..." (unless it's there already).
- Searching the GEX and JLB docs looks inside every category, and each finds the other's commands.
- Keyboard shortcuts: GEX settings → Shortcuts lists every action with its keys; click one and press new keys (several per action; red shows two on the same key). They're kept for every project.
- The Sprite editor works like Aseprite: its menus (File, Edit, Sprite, Layer, Frame, Select, View), a context bar with the tool's options, the color bar on the left, the tool bar on the right (tools that share a button: right click it), a status bar, and Aseprite's keys (B, E, I, G, Shift+G, L, U, Shift+U, M, Shift+M, Q, W, V, H, Z, X, [ ], + -, 1 to 6, Tab, Alt+N, Ctrl+D...). New: elliptical marquee, lasso, magic wand (with add, subtract and intersect), zoom tool, contour, Ctrl to move with any tool, Fill and Stroke, invert and reselect, select content. Shading is the pencil's Shading ink. Its keys only work while the mouse is over it, and win there.
- Node shaders: + Asset → Node shader makes a .jshader, a shader of boxes and wires (no code) for a Sprite2D, the whole screen or a Mesh3D. It goes wherever a .wgsl does and the blueprint view shows it as you change it; the WGSL button shows the code it makes.
- Game Center: achievements and leaderboards on iPhone, iPad and Mac (Project settings → Online; the player signs in as the game starts). Google Play Games ids can be set for each achievement and board too; they aren't sent yet (the Android player doesn't carry Google's library yet).
- Icons in the File, Edit and View menus.

New in 0.8.8:
- Origin fixed: it moves everything in the object, children and collision shape too, by that much (-45, -45 is 45 left and up), and the object turns and scales around its position, where the move, turn and scale handles and script wires stay. Give a 90 px character -45, -45 and it turns around its middle. (Origins set in 0.8.6 or 0.8.7 move the other way now: flip their signs.)
- Exported desktop games are much smaller: they run gex-game, the player alone, instead of the whole of GEX (downloaded once per version, like the other players; without the internet GEX still exports with itself as before).
- Script errors read plainly: the file and line, the line of code, and a hint for the usual mistakes (comparing numbers in IF, a misspelled name with "Did you mean…?", how many inputs a command takes). The call chain and variables fold away under "details".
- Script errors show for a few seconds in the corner of built and exported games (Project settings → General: Show script errors in the game), so a player can tell why something stopped.
- A crashed game names itself and keeps its log (log.txt) in its own save folder, not GEX's.
- IMPORT and LOAD take res:// paths: IMPORT "res://scripts/helpers.jlb" works from any folder.
- Project settings, Data, Editor and Appearance settings are kept as you change them, each with Undo (Project settings also has Undo all).
- Every built-in property has a tooltip.
- The Timeline, Profiler and Sprite windows only float over blueprint tabs; over a script they step aside and come back with the blueprint.
- The editor no longer redraws while nothing happens: changed files are noticed without it, and particles play in the view at up to 30 frames a second while GEX is in front (the view tools' Particles switch holds them still).
- The 2D/3D switch is a clear two-button switch; folders show open when open; no gap under empty custom properties; Tutorial 1 matches today's Assets panel; keyword examples in the docs show properly.
- Sturdier: a crash on one thread no longer takes down others that share data with it.

New in 0.8.7:
- Aseprite files (.aseprite, .ase) work everywhere a picture does: give one to a Sprite2D (or anything that takes a picture) and it shows its frames as a sprite sheet, with its tags as animations to play with ANIMATE, nothing to set up. A .sprite settings file beside it can still set its origin, mask and speed.
- The Sprite editor saves Aseprite files as Aseprite files, keeping layers (opacity and blend modes), frames and their times, tags and palette: edit in GEX and Aseprite back and forth. Nothing extra is written beside them.

New in 0.8.6:
- Origin: every object's Transform has Origin x, y and z: the point of the object that sits at its position and that it turns and scales around. What it draws, how it's clicked and its collision shape move by it; what's inside it doesn't. Scripts: self.origin_x, origin_y, origin_z (TWEEN and the Timeline can change them too).
- Sprite editor: it edits pictures themselves (PNG, JPEG, GIF, BMP, TGA, WebP, TIFF, ICO, QOI, PNM), saving in their own format; the .pixel file is gone. Frames are saved as a sheet in the picture with its sprite settings, tags included as the picture's animations (a Sprite2D showing it can play them). + Asset → Sprite makes a .png. Layers are merged when saved. Aseprite files still open, and save as a .png beside them.
- Every color picker has a Hex field: paste or type #rgb, #rrggbb or #rrggbbaa, and Copy copies the code.
- Instances start folded in the Blueprint panel.
- GEX remembers how wide you made the Blueprint and Assets panels and how tall Properties/Events is, across projects and restarts.

New in 0.8.5:
- Color picker: the color-wheel button at the top (or Edit → Pick a color), then click anything in GEX: its color's hex code (#rrggbb) is copied, and the picker turns itself off. Esc or a right click cancels.
- Assets panel:
  - Two tabs, Assets and Data. Data holds the project's GLOBAL variables, of any type (tables too, tables inside tables): every script has them from the start as GLOBAL.name.
  - + Asset (a menu like + Object: 2D, 3D and UI Blueprint, JLB Script, neoScript, Sprite, Sfx, Import asset…) and + Folder. Import files… stays at the bottom.
  - New assets and double-clicked ones open as tabs at the top (right-click → Open as a window for a floating one).
- Properties panel:
  - Custom properties come first, with one + Property button: Number, Text, Switch, Color, Vector 2, Vector 3, Asset or Table (named and numbered entries, tables inside).
  - Every section starts open, and each object (and each instance) remembers which ones you folded and where you scrolled, across tabs, projects and restarts.
- Blueprint panel: right-click → Add child shows the same menu as + Object (with Terrain).
- Events panel: right-click a script → Open in new tab.
- File → Project settings and GEX settings open as tabs at the top.
- New windows open the size of what's in them (as far as the blueprint area allows), inside the blueprint area.

New in 0.8.4:
- Materials (every part optional: nothing looks different until you set it):
  - Roughness maps (per-pixel gloss), metal (a number and/or a map, with highlights and reflections tinted by the surface), sky reflections (amount and blur, stronger at glancing angles), ambient-occlusion maps, and height maps for parallax depth (scale and invert). They're in each Mesh3D's Material settings.
  - glTF models use their own normal, roughness/metal and occlusion maps (turn off with model_maps).
  - One click: right-click a downloaded material folder → Use as material on the selected Mesh3D (Poly Haven, ambientCG and the usual names: color, normal, roughness, metal, displacement, AO), or the button that appears after downloading one in Find assets online. Right-click any picture → Use on the selected Mesh3D as → any slot.
  - Settings → Graphics: material maps, height maps (and their quality) and reflections can each be turned off.
- Terrain: a Mesh3D with mesh "terrain" is ground shaped by a heightmap picture (white highest), as detailed as you like; it has collision, and HEIGHT_AT(terrain, x, z) gives the ground's height at a point.

New in 0.8.3:
- Collisions:
  - Collider2Ds (and bodies) touch anything solid: solid TileMap2Ds and solid sprites. COLLIDING() lists them and on_collide_start/on_collide/on_collide_end run for them (the other object is the tile map or sprite). An object's own solid parts don't count against it.
  - COLLIDING() is as things are right now, not a frame behind: move, then check, in the same event.
- Projects kept on GitHub: opening one brings in what your other computers sent, and what you saved goes up when you close the project or GEX (or press Sync now), not every few minutes. When the project is already the same as GitHub file for file, nothing is sent.
- Sprite editor:
  - New tools: Shade (moves pixels along the palette: left button forward, right button back), Spray, and Gradient (dithered for pixel art, or smooth).
  - Sprite menu: turn left or right, outline (with or without corners), replace color, adjust colors (hue, saturation and brightness, shown as you change them), and add a picture as a new layer.
  - Tiled view (the sprite repeated around itself, for tiles) and a live preview at real size.

New in 0.8.2:
- Sprite editor: draw pixel art in GEX. Right-click a folder in Assets → New sprite (pixel art), or right-click a picture → Edit in Sprite editor.
  - Tools: pencil (with pixel-perfect lines), eraser, line, rectangle, ellipse (outlined or filled), fill, color picker (or Alt+click), select, move and hand. Brush size, mirror drawing and a pixel grid work with them; the right button draws with a second color.
  - Layers (show/hide, opacity, order, copy, merge down) and animation frames (add, copy, reorder) with onion skin and a Play preview.
  - Tags name runs of frames as animations; Use on Sprite2D gives the selected Sprite2D the sheet with its tags as animations.
  - A palette kept in the file; load any palette from lospec.com by its name.
  - Canvas size, scale ×2/×3/×½, flips, copy/cut/paste of a selection, undo and redo, and export to an animated GIF or a single frame.
  - The source is a .pixel file. Saving also writes the sprite sheet (.png) and its sprite settings, so it works anywhere a picture does.
  - Aseprite files (.aseprite, .ase) open in it with their layers, frames, tags and palette (right-click → Edit in Sprite editor); double-clicking one still opens Aseprite if you have it.
- Scripts:
  - Ctrl+Z and Ctrl+Y undo and redo typing in a script (they used to undo the blueprint instead).
  - Enter between brackets ({}, () or []) opens them up: the cursor goes on an indented line and the closing bracket on the line below.
  - Each step of indenting has its own color, a thin line and a faint band (Appearance → Code → Colored indents to turn it off).
  - Ctrl+wheel over a script makes its text bigger or smaller (Ctrl+0 puts it back).
  - The empty line after a script's last line break no longer has a line number.
  - Script windows: GEX Docs (was Commands) and the new JLB Docs, the whole .jlb language reference, searchable. The Vim button is gone (":vim" in the command line still switches Vim keys).
  - Events → New script asks for the script's name first.
- Interface size: GEX settings → Editor makes all of GEX bigger or smaller (Ctrl+plus and Ctrl+minus too, and they're remembered).
- Grid: GEX settings → Editor sets the size of the grid's squares (x and y in 2D, and in 3D) and where it starts from the blueprint's origin (x, y, z).
- Assets panel:
  - Scripts attached to any object or blueprint aren't listed (open them from the object's Events); only scripts nothing uses are.
  - Import files… (now on every system) and Find assets online (was Get free assets) are at the bottom of the panel. Open project folder is in the File menu, and undoing a file change is in the Edit menu.
- Find assets online and Sprite settings are tabbed windows like the others.

New in 0.8.1:
- Achievements and score boards: Project settings → Online. Name your achievements and boards there, and they work in scripts at once: ACHIEVE("first_coin"), ACHIEVED, ACHIEVEMENTS, POST_SCORE("high_scores", score), BEST_SCORE, plus the events on_achievement(name) and on_online(service, what, ok, message). They're always kept on the player's computer.
  - Newgrounds (medals and scoreboards), Game Jolt (trophies and score tables) and Steam (achievements) get them too in Build and exported games: give each achievement its id there. ONLINE_LOGIN and ONLINE_USER sign players in and give their name; games played on Newgrounds' or Game Jolt's site are signed in already.
  - Secret keys are kept in online_keys.ron beside the project, which GEX keeps off GitHub. Exports for Windows, macOS and Linux copy Steam's library next to the game.
  - itch.io has no achievement or score service, so there they stay on the player's computer.
- Free assets: Assets → More → Get free assets. Browse Poly Haven (textures, HDRI skies, 3D models) and ambientCG (materials, HDRI skies, decals) with pictures and search, and download one (1K, 2K or 4K) into the project's assets folder with a CREDITS.txt. All of them are CC0, free for any use. There are links to Kenney, Quaternius, OpenGameArt, itch.io's free assets, Freesound, Sonniss and Lospec too.
- Dropping a .zip on GEX unpacks it into the open folder (for asset packs downloaded from those sites).

New in 0.8.0:
- Prefabs: "+ Instance" now starts with ready-made objects. Each one copies its blueprint and script into the project's prefabs folder (they're yours to change) and adds the input actions it needs.
  - Always there: Platformer player (with coyote time, jump buffering, short hops, hits and checkpoints), Top-down player, First-person player (mouse look, sprint), and a Score and health display.
  - Turn on GEX settings → Editor → "Offer more prefabs" for coins, hearts, keys, chests, platforms, moving platforms, doors, jump pads, checkpoints, goals, spikes, walking enemies and spawners (2D), and coins, crates and jump pads (3D). They work together through events (score_changed, health_changed, player_hurt, checkpoint, key_taken, level_done...).
- Sound maker: Assets → New sound effect makes a .sfx file, a retro sound built from a few numbers (sfxr). Click Coin, Laser, Explosion, Powerup, Hurt, Jump, Blip or Random for a new one, Vary for a close variation, or move any of the sliders; it plays as you change it. Export .wav is there too. A .sfx plays anywhere a sound does (Sound objects, PLAY_SOUND).
- New script command SFX: SFX("coin") makes and plays a new sound on the spot (a seed gives the same one each time); SFX("res://hit.sfx") plays a .sfx a little different each time.
- Transparent windows: Project settings → Display → transparent makes the game's window see-through wherever the game draws nothing. With WINDOW_BORDERS(FALSE), the game can be any shape (Build and exported games).

New in 0.7.9:
- Play runs the game from its main blueprint, the way players start it (F6 still runs the blueprint you're editing). Build does the same.
- Making something new in the Assets panel (a blueprint, script, folder...) picks its whole name, so typing replaces it.
- In Events, right-click an attached script's name for Open, Detach, Copy path, Rename, Show in file manager and Delete (Delete takes it off every object and moves the file to the project's .trash).
- New script commands for the game window (Build and exported games): WINDOW_BORDERS (hide the title bar and edges), WINDOW_ON_TOP, WINDOW_CLICK_THROUGH, WINDOW_POSITION, WINDOW_ICON and WINDOW_MINIMIZE. WINDOW_TITLE was already there.
- Splash screen (Project settings → General): a picture on a color, with the game's name if you like. It shows as the game opens, for as long as you set, fades in and out, and a key or click can skip it. The game waits until it's done.
- Windows installer options (Project settings → General): publisher, a welcome message, a license players must agree to, whether the desktop shortcut starts ticked, whether players can choose the folder, and a Play button at the end. Re-export to get them.

New in 0.7.8:
- Themes (GEX settings → Appearance): change how GEX itself looks; exported games aren't affected. The default look is the same as before.
  - Built-in themes to click: GEX Dark, GEX Light, Midnight, High contrast, Frutiger Aero, Skeuomorphic, Metallic and Glass. Editing one makes your own copy. Themes can be imported and exported as .gextheme files, with their fonts and pictures inside.
  - Colors: every color is listed in labelled groups, or you can make them all from three colors (background, text, accent).
  - Code: each kind of word can have its own color, slant, underline and background. You can also set the code font and size, letter spacing, line numbers, the cursor's line, indent guides, the cursor, the selection, and neoScript rows.
  - Shapes: corners for buttons, windows and menus; five tab styles; spacing; outline width; shadows; fade time; scroll bar width.
  - Fonts: any font on your computer, or a .ttf/.otf file, for the editor and for headings, plus overall text size.
  - Effects: stack them on any kind of surface (backdrop, bars, panels, windows, menus, buttons, Play/Build, fields, check boxes, switches, scroll bars, tabs). Each effect can show always, at rest, when pointed at, when pressed, when picked or when typing. There are 19 kinds: color, gradient, round gradient, gloss, bevel, inner shadow, shadow, glow, outline, grain, brushed metal, sheen, stripes, bubbles, waves, picture, real blur of what's behind, your own JLB drawing script, and your own WGSL shader. Both script kinds can start from a working example and update within a second when you edit the file.
  - Layout: the Blueprint/Properties column and the Assets panel can each go left, right or float as a window. Properties can sit above the object list, the console can sit at the top, and the menu bar can sit at the bottom. Play/Build can sit at the right, and the project name can be hidden.

New in 0.7.7:
- neoScripts: scripts made of rows instead of typed code. Each row says when (created, every frame, a key pressed, a message...), checks conditions (compare two values, or a check like KEY_DOWN, each can be turned around with NOT, all or any of them) and does actions (change a value, or any engine command, picked from the same groups as the Commands window). Rows can have sub-rows, notes, be turned off or moved, and a condition or action can be a small piece of JLB when there's no row for it. They run exactly like JLB (problems show on their row), and "Convert to JLB…" turns one into a typed script after asking (it can't be turned back; a copy goes to the project's .trash). "+ Script" and Events → New script offer both kinds; GEX settings → Editor chooses which comes first.
- A correction to 0.7.6: an Android game opened within a moment of being installed or updated may still close (Android restarts it then, which the window library GEX uses can't follow); open it again. It no longer freezes there.

New in 0.7.6:
- Phones and browsers fill at most a quarter of the memory with a game's pictures as it starts (192 MB instead of 768 MB), so a game with a lot of art isn't stopped by the phone for taking too much.
- Saving a blueprint that's open in other tabs keeps their objects the same objects for Work together (they used to look deleted and made again to everyone else).
- A window kept as a tab at the top (GEX settings, say) is a window again on the start screen after the project closes (it used to stay hidden there).
- Escape closes Find in files only from its search box (typing Escape in a script with Vim keys closed it).
- Opening a script that's kept as a tab at the top shows that tab (instead of opening it a second time over the blueprint).
- Multiplayer hosts let go of connections that don't say hello within 20 seconds.
- Windows installers of exported games: installing into a folder that already has other things in it (Documents, the desktop) puts the game in a folder of its own there, and uninstalling takes away only what the installer put there (it used to delete the whole folder it was installed in, with everything else in it). Re-export games to get this.
- Build no longer copies the project's export folder (exported games) every time.

New in 0.7.5:
- Android games no longer freeze ("isn't responding") when Android restarts their screen: a change to the phone's settings (font size, language, the carrier's code loading after a restart...) made Android restart the game's activity and wait for it, which it never answered. Games now handle every such change themselves (re-export them to get this), and if Android does close the activity, the game ends cleanly.
- Scripts' tabs move the same way: drag one onto another script window's tabs to keep them together, out to give it a window of its own, or onto the tabs at the top of GEX to have it fill the whole area (and down from there to put it back over the blueprint).

New in 0.7.4:
- Every window (Project settings, Export game, GEX settings, Work together, Find in files, Timeline, Profiler, Sprite, Commands) has a tab with its name across its top, like the blueprint tabs, instead of a title. Drag a tab onto another window's tabs to keep them together in one window, drag it out to make it a window of its own (a window with one tab just moves), or drag it onto the tabs at the top of GEX to have it fill the whole area; drag it down from there to make it a window again. Pages inside a window (General, Display...) stay a row of tabs of their own.

New in 0.7.3:
- Build plays the game exactly as the editor shows it. An open blueprint that used another one (as an instance) kept showing that one's old version after it was changed and saved in its own tab, while the file the game reads had the new one; saving it then wrote the old values down as changes of its own (a tileset of nothing, so Build drew the tile map as white squares). Saving a blueprint now updates every open tab that uses it.
- A TileMap2D with no tileset draws nothing (it used to draw white squares).
- z decides what draws on top in 2D: higher z over lower, a child's z added to its parents', and the same z in Hierarchy order. TileMap2D no longer starts at layer -5 nor Label2D at 10 (layer adds to z, 0 for every kind). Clicking (on_clicked, OBJECTS_AT) and particles go by the same order. Scaling 2D objects in the view no longer changes their z.
- Project settings save when the window is closed with its X (changes showed at once but were only written by Save, so a closed window lost them when the project was opened again).
- Snap, Grid and Colliders above the blueprint view are kept as you leave them, for each blueprint (or one set for the whole project), and come back when you open the project again. GEX settings → Editor chooses which, and what they start as.
- A game started by Build writes its own log (build.log) instead of emptying GEX's.

New in 0.7.2:
- A picture changed by another program (a paint program, Aseprite) shows the new version within a second everywhere in the editor: the tile palette, the blueprint view, sprite sheets, previews and UI images. The tile palette used to keep showing the version from when it was first opened.

New in 0.7.1:
- + Instance lists only blueprints, by name and icon, in folders that open and close like Assets.
- Drag a blueprint from Assets onto the Hierarchy to place it in the open blueprint, or onto the tabs at the top to open it in a tab of its own.
- No two blueprints can share a name (even in different folders): renaming to a name that's taken says which blueprint has it, and new ones get a free name.
- The 2D/3D switch makes the blueprint a 2D or a 3D one (it used to jump back to 2D). Undo turns it back.
- Right-click anything in Assets (Built-in and linked folders too): Open, and Copy path for using it in scripts.
- Messages at the bottom of the left column are as wide as the column.

New in 0.7.0:
- Fonts look the same everywhere: a font a game asks for by name (font: "Times New Roman") is copied into the exported game from the computer exporting it, and used on every system, phone and browser. Export lists them: check each one's license lets you share it (fonts that come with Windows or macOS usually don't; free fonts do). Game text and interface text load fonts the same way.
- Every export comes as an installer or a portable copy (File → Export game → As):
  - Windows: a Setup.exe that installs for whoever runs it (no administrator), with a Start menu shortcut and an uninstall entry in Settings → Apps; or a portable .zip.
  - macOS: a .pkg that installs the app into Applications; or the app in a .zip.
  - Linux: a .deb for Ubuntu, Debian, Mint and the like (menu entry, icon, a command to start it); or a portable .zip.
  - Web: an installable web app (Install in Chrome and Edge, Add to Dock in Safari; plays offline); or a plain page. Both as a .zip ready for itch.io.
  - Android: the .apk, or an .aab for Google Play (signed with an upload key GEX makes and keeps).
  - Zips keep programs runnable, even when made on Windows.
- Videos play in browsers (through the browser's own decoder) and on Android and iPhone.
- Multiplayer from browsers: the web version of a game can join a host (Windows, Mac, Linux, Android or iPhone), over a WebSocket the host takes on its usual port. Pages on https (itch.io) need a wss:// address, which a free tunnel gives (docs/EXPORT.md).
- gex --export <project> <system> <installer|portable|store> <folder> exports from the command line.

New in 0.6.0:
- Export for every system: Windows, macOS, Linux, the web, Android and iPhone/iPad, from File → Export game. The player for each system is downloaded the first time you export for it (once per version of GEX) and checked against this release's checksums; no SDKs, accounts or other tools needed. More in docs/EXPORT.md.
  - Web: a folder to put on itch.io, GitHub Pages or any web server. Games draw with WebGPU, or WebGL 2 where a browser doesn't have it; saves go in the browser's storage.
  - Android: an .apk for Android 8 and newer, signed with a key GEX makes and keeps on your computer (keep it: updates to an installed game need the same key).
  - iOS: an .ipa to sign with your Apple ID (free with Sideloadly or AltStore, lasting 7 days) or a paid Apple developer account.
  - macOS: GEX itself now runs on Macs (Apple Silicon and Intel), and is the macOS player. Exported from Windows, a Mac app also comes as a .zip, which keeps it runnable.

New in 0.5.6 (0.5.5 never made it out: its build stopped on a test that failed by chance, now fixed):
- Projects keep only the settings you changed, so better defaults reach them. Projects from before this version wrote every setting down; the old defaults that blurred things (FXAA, smooth scaling, pixel sprite filter) become the new ones when they're opened. Settings you chose stay.
- New sprite filter "sharp", the default: crisp pixels when a picture is enlarged, and clean edges without blur or shimmer when it's shrunk (smaller copies of each picture, read a little sharper than usual). "pixel" and "smooth" are still there.
- Big pictures (256×256 and up) are kept compressed in video memory (BC7): about a quarter of the memory, with almost no visible change. The compressed copy is made once in the background and kept in GEX's cache, so the first run of a game makes it and later runs load faster. Graphics setting texture_compression: big or off.
- LOADING_PROGRESS(): 0 to 1, how much of what's being got ready is ready, so a loading screen can wait for everything instead of a fixed time.
- The stutter log: frames that take much longer than usual are written to <user data>/GEX/logs/<game> stutters.log with what happened in them (scripts, physics, pictures uploaded, shaders built, text made, time outside GEX). The console says where it is when the game stops.
- Nine-slice Sprite2Ds: `slice` keeps that many of the picture's pixels on each side at their size when the sprite is stretched (panels, frames, buttons in the game world). DRAW_SPRITE takes `slice:` too.
- Video: a Sprite2D's `video` (an .mp4) plays as its picture, with its sound. video_playing, video_loop and video_volume; VIDEO_PLAY, VIDEO_PAUSE, VIDEO_SEEK, VIDEO_TIME, VIDEO_LENGTH; on_video_end(). On Windows any .mp4 Windows can play works; on Linux, H.264 without B-frames.
- When a game starts, every picture in the project loads in the background (as many as fit in about 768 MB of video memory) and its sprite shaders are built on another thread, so menus show at once with no pause or pop-in. Pictures on screen go first.
- Shrunk pictures no longer get dark edges around see-through parts.

New in 0.5.4:
- No more soft edges by default. With scale_mode fit, the game is drawn at the size it's shown instead of being drawn small and stretched, so sprites and text stay sharp in a big or full-screen window. scale_filter is now pixel and antialiasing (FXAA) is off unless a project turns them on.

New in 0.5.3:
- Open scripts and blueprints changed by another program (another editor, files copied in) are noticed: read again when they have no unsaved changes, and never written over with the old copy. With unsaved changes, yours are kept and the other version goes to .trash.

New in 0.5.2:
- Text (Label2D, DRAW_TEXT) is drawn pixel for pixel at the size it's shown, as sharp as text in a browser: it used to be made at a nearby size and stretched, which blurred it.

New in 0.5.1:
- Label2D, DRAW_TEXT and TEXT_SIZE can use a font installed on the computer by its name (font: "Times New Roman"), with look-alikes where it's missing (Liberation Serif, Arimo...).

New in 0.5.0:
Drawing
- on_draw_gui(), and screen: TRUE on any DRAW_*: drawing in the window's pixels over everything, whatever the camera does (GameMaker's Draw GUI). MOUSE_SCREEN_X/Y, TO_SCREEN and TO_WORLD go between the two.
- Canvas2D: a picture placed in the blueprint that scripts draw into (DRAW_* with target:), keeping what's drawn until CLEAR_CANVAS, like Scratch's pen. SURFACE_CREATE / SURFACE_FREE make ones in scripts, like GameMaker's surfaces.
- Full-screen shaders: the graphics setting post_shader, or POST_SHADER(file, values) from scripts (fn post(color, uv, time, values), post_texture(uv) to read the picture anywhere).
- SET_CURSOR: a picture as the mouse pointer, or the pointer hidden.
- Pictures can be made into sprites in Assets (Make a sprite…): frames, origin, speed and mouse mask kept with the picture, used by every Sprite2D and DRAW_SPRITE showing it, playing by itself.
- Text colors take short hex too ([color=#f80]).
Scripting
- SPAWN runs the new object's on_create right away, so the next line can use what it set up.
- Persistent objects (a tick in the Inspector) come along into the next blueprint with their variables, like GameMaker's.
- OBJECTS_AT and OBJECTS_IN find objects by place without physics; TEXT_SIZE measures text exactly as it's drawn; HAS_GLOBAL and GLOBAL_OR; READ_FILE and READ_JSON read the project's data files.
- Clicking labels (on_clicked, POINT_ON, picking them in the editor) uses the text's real size.
Editor and engine
- The Profiler shows every event's time by script over the last second, and the slowest frames.
- Find in files: a blueprint result selects the object it's about.
- Pictures loading in the editor show as a faint box; pictures not drawn for a while are let go when video memory runs short; text that changes every frame no longer piles up.
- Each computer's linked folders (Half-Life 2, asset folders) are kept on that computer (.gex/mounts.ron), not in the shared project file.
- A test build stopped from the editor closes properly (its saves are written).
- A picture changed while the game runs is measured again (sizes, click masks).

New in 0.4.4 (checking today's changes together):
- A short decimal read back from a property or a save is exact again: SET(obj, "speed", 0.3) then GET, or SAVE_DATA then LOAD_DATA, gives 0.3, so `== 0.3` holds (it used to come back as a near miss).
- Clicking a Label2D (on_clicked, POINT_ON, and picking it in the editor) uses its real block: [color=...] tags take no room and wrap_width wraps it. The editor picks labels and sprites by layer, as they're drawn.
- A new test runs objects being made and removed, a script reloading with a new event, SET, saves and a blueprint change together, so the lookups GEX now keeps between frames are checked against all of them.

New in 0.4.3:
- Saving writes only the files whose contents changed. A blueprint, script or project settings that weren't changed are left exactly as they are, even when they're laid out differently from how GEX writes them, so a project synced with GitHub (or shared with Work together) sends only what you really changed, and saving can't put an old copy back over a file another computer changed. Files are replaced in one step, so a sync never picks up a half-written file.

New in 0.4.2 (speed):
- Pictures load in the background: a big one showing for the first time no longer freezes the game (it used to stall a frame for up to a tenth of a second or more). Pictures placed in a blueprint load as it starts; PRELOAD(files or a folder) loads others early.
- Scripts' arithmetic is 2-3 times faster: fractions like 2.5 or 1/3 no longer use the big-number code (results are exactly the same).
- Events cost far less per object (1000 objects with on_step: about 3x faster), and events most objects don't have cost nothing.
- Drawing thousands of sprites, tile maps and particles takes about half the time; off-screen sprites are skipped.
- SAVE_DATA writes in the background; a built game no longer copies its whole object tree a few times a second.
- Moving to another blueprint reuses scripts already read.
- The selected tab is drawn in front of the tabs next to it (their slanted edges used to cover it).

New in 0.4.1 (what remaking a Scratch game and a GameMaker game needed):
- Label2D text is drawn in layer order with sprites (under or between them), turns and scales with its object, and has align, valign, wrap_width and an outline.
- Sprite2D: pivot_x / pivot_y (the point it sits at and turns around), color effects (brightness, hue, saturation, invert) and custom sprite shaders (a .wgsl `fn sprite(...)`, with value_1–value_4 from scripts); GameMaker shaders port line for line.
- DRAW_SPRITE(file, x, y, [options]): GameMaker's draw_sprite_ext and more (frames, regions, scale, rotation, pivot, tint, alpha, layer, blend, effects, shaders). Every DRAW_ command takes an options table, including layer.
- Mouse events on 2D objects: on_mouse_enter, on_mouse_leave, on_clicked, on_click_held, on_click_released (mouse_precise counts only visible pixels); POINT_ON and IMAGE_SIZE.
- SPAWN takes starting values: SPAWN(file, x, y, [hp: 5]) sets the new object's variables before its on_create.
- GLOBAL variables last across CHANGE_BLUEPRINT, as the docs always said; `LOCAL d @= GLOBAL.save` works; events written in an IMPORTed file run.
- Particles2D: animated textures (sprite sheets, over each particle's life or at a rate, from a random frame), a starting angle (start_rotation), facing the way they fly, three colors, acceleration, damping, gravity direction, wiggle, a spawn rectangle, random size and lifetime, non-square particles.

New in 0.4.0 (GitHub for the whole of GEX):
- GEX settings (Settings on the start screen, File → GEX settings in a project): sign in to GitHub once, for every project; and the update settings, which used to be in the View menu.
- New projects can be kept on GitHub: tick "Keep it on GitHub" (on by default once signed in; changeable in GEX settings). An existing project: Project settings → GitHub. A project kept on GitHub stays linked and saves to and loads from it by itself whenever it's open.
- Projects on your GitHub that aren't on this computer yet are listed on the start screen with your own; one click gets and opens them. The separate "From GitHub" window is gone.
- New projects start empty: the sample 2D game, 3D game and demo games are gone.

New in 0.3.9 (polish):
- Tabs: the one showing is taller and darker, the others shorter and lighter. The 2D/3D buttons are one switch (blueprints with only 2D things in them stay in 2D).
- Arrows (→) and other symbols show everywhere instead of empty boxes.
- Start screen: projects listed by when they were last worked on.
- Inspector: property names in words ("Border color"; scripts' names in the tooltip), numbers without stray decimals, rotation as "45°", colors with an edge and their hex value. Selected UI objects are outlined. The object list gets more room.
- Rename objects with F2 or a double-click; Cut, Copy, Paste and Select all in the Edit menu and the right-click menu, with their shortcuts. Shortcuts (Delete, F2, Ctrl+C...) work right after clicking in the object list.
- File → Open project (recent ones, or a folder); closing or switching projects saves first.
- Right-clicking an object selects it. The Timeline and Profiler open in different places and stay off the Commands page; windows close with their project.
- Assets: picture names under their thumbnails, a play button on sounds, "+ Blueprint / + Script / + Folder / More".
- Project settings: one Save and a Cancel that puts everything back; Updates moved out of it.
- Work together: a Browse button for where to put the copy (Windows).
- While playing, the editing tools step aside, and the view says which blueprint the game is in when it has moved on.

New in 0.3.8 (Sync with GitHub, gone over):
- Works with Work together: while you share a linked project, changes from GitHub wait until what others are typing is saved; a joined copy never syncs on its own.
- Line endings are kept exactly as GEX writes them (no Windows CRLF conversion), and file names of any kind come through.
- A sign-in that's needed shows as "Sync: sign in" with a button, instead of windows popping up in the background; turned-down sign-ins are forgotten so Git asks again.
- Offline, sign-in and deleted-repository problems are told apart; after one, it tries again soon.
- If both computers send at once, it brings in the other's changes and sends again instead of failing.
- Closing a project sends its last changes in the background (no freeze); quitting GEX waits briefly only when there's something to send.
- "Syncing…" only shows for real syncs (no flicker every 20 seconds); Git is looked for once, not every frame.
- From GitHub opens the copy already on this computer instead of making a second one; a failed download leaves nothing behind.
- Stopping and linking again reuses the same repository; conflict copies keep their file endings ("player (other computer).jlb").

New in 0.3.7:
- Sync with GitHub (File menu): keeps a project the same on all your computers through a private repository on your GitHub account. What you save goes up on its own; what you did elsewhere comes in when the project opens, every two minutes and when it closes, and open scripts and blueprints update in place. From GitHub on the start screen gets a synced project onto another computer. Conflicting changes keep the newer version and put the other aside; each computer keeps its own Half-Life 2 location. Uses Git (GEX can install it on Windows); the GitHub sign-in stays with Git.

New in 0.3.6:
- Timer object: counts down from wait_time and runs on_timeout(name) on itself and its parent (and on_timeout_<name>() everywhere); repeats or runs once; PLAY / STOP start it over or stop it.
- UI layout: Row, Column and Grid place the UI under them (sized to fit, so anchors center whole groups); ScrollBox stacks UI in a box you scroll with the wheel or its bar, clipping what's outside.
- Checkbox (on_toggled) and Slider (on_value_changed, with min, max and step).
- Selected UI objects are outlined in the editor (they used to be hidden behind the UI), and layout objects show a faint outline.

New in 0.3.5:
- Updating no longer keeps old copies of GEX: the replaced version (and any kept by earlier updates) is removed when the new one starts. The "Go back to…" button is gone with it.

New in 0.3.4:
- REX, the assistant panel, is gone from the editor.

New in 0.3.3 (Work together, gone over end to end):
- Joining never copies over another project with the same name; joining again updates your earlier copy (files removed by the sharer go, your new files are shared, and files you changed are kept aside in "Name (your changes)" before being updated).
- When the sharer stops (or closes GEX), everyone's told at once instead of trying to reconnect for a minute.
- Play together: people who join mid-game join the game, and when the sharer stops their game everyone's stops.
- Scripts and blueprints changed on the sharer's computer by another program reach everyone.
- Mounted-folder files that change are sent again; the window shows files still on their way; textures reload once per batch instead of per file.
- Security: others' project settings can't mount folders on your computer; paths can't leave a mount (drive letters, backslashes); connections that never prove the code are dropped after 20 s, and only a few may try at once; incoming messages only take memory as their data arrives.
- Faster with big blueprints: your blueprint is compared with the shared one often only while you're working on it.
- "Stop sharing" asks first while others are there; joining saves the project you had open.

New in 0.3.2:
- Working together shares mounted assets: files from Half-Life 2 or mounted folders that the project uses reach everyone (only what's used, never all of Half-Life 2), fetched as soon as anyone's GEX needs one. Each computer keeps its own mounts.
- Images, models and sounds changed by others show the new version at once.

New in 0.3.1:
- Work together and multiplayer games use ZeroTier: the ZeroTier address is listed first (each address has its own Copy invite), MY_ADDRESS() gives it, and Work together can allow GEX through the Windows Firewall on every network type (ZeroTier networks count as Public).

New in 0.3.0:
- Work together: invite codes and encrypted sessions; blueprints merge property by property and objects keep who they are through renames; chat, follow someone, play together; view-only and remove for the host; reconnects by itself, keeping changes made meanwhile; a progress bar when joining.
- Updates: checked against the release's SHA-256 list; install by itself, ask first, or don't check; checks every 6 hours; download progress.

Website: https://asdfboy.github.io/gex/
