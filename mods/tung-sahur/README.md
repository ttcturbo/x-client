# Tung Tung Sahur (Fabric, Minecraft 1.21.11 / 26.1 / 26.2 / 26.3)

Client-side mod:

- **Kill effect** – when you kill a player (or a mob, if turned on) by hitting them (finished off by anything within
  10 s) or with a respawn anchor, bed or end crystal you set off, the body freezes standing while a light pillar
  and fire rings rise around it. Tung Tung Tung Sahur appears behind it, drums "tung tung tung", bonks it on the head
  with his bat, the body falls forward and both slowly fade away.
- **Skin swapper** – shows players as Tung Tung Sahur or an alien. "On me" = you, "On others" = other players,
  both = everyone. Tung Tung Sahur is drawn a little taller than a normal player.
- **Talking mouths** – with Simple Voice Chat installed, mouths open while that player talks.
- **Moves like a Minecraft player** – head turn, hip twist when strafing, walking, crouching, swimming, elytra,
  attacking and holding items all follow Minecraft's own player animation.
- **Armour and items** – armour stays vanilla and the skin fits inside it, face and hands still showing; held items
  sit in its hands.
- **First-person hand** – with the skin on "me", your hand is the skin's hand too, sitting where Minecraft's fist is
  (so items, and X Client View Model's Show Hands, line up with it).
- **Options** – Mod Menu's Configure button, or the key **K** (change it in Controls). Saved in `config/tungsahur.json`.

Needs Fabric API. Mod Menu and Simple Voice Chat are optional.

## Build

```
gradlew build            # all four versions, jars collected in build/libs
gradlew :26.3:build      # one version
```

`src/main` is shared; `versions/<mc>/src/main/java` holds the few files that differ per Minecraft version
(a file there replaces the same-path file in `src/main`).

## Models

Both characters are free Sketchfab models (CC-BY-4.0, see `src/main/resources/assets/tungsahur/CREDITS.txt`):
"Tung Tung Tung Sahur" by sg6809310 and "Alien (A-Pose)" by kril. Download each as glTF, then
`tools/blender/import_models.py` cuts it into Minecraft body parts (head, body, arms, legs, a jaw for the talking
mouth, Tung's bat), moves Tung's bat into his hand, drops the alien's A-pose arms, adds a mouth inside and the alien's
teeth, decimates it, re-bakes the texture and exports `assets/tungsahur/models/*.tsm` + `textures/entity/*.png`:

```
blender --background --factory-startup --python tools/blender/import_models.py -- tung  <tung>/scene.gltf  src/main/resources <preview_dir>
blender --background --factory-startup --python tools/blender/import_models.py -- alien <alien>/scene.gltf src/main/resources <preview_dir>
```

In game each part follows the matching part of Minecraft's own posed player model, so the skins move like a normal
player: head turn, hip twist, walking, crouching, swimming, elytra, attacking, holding items. Armour stays
exactly vanilla: a part under a worn piece is fitted inside that piece's vanilla shape (head in the helmet with the face
showing through it, body and arms in the chestplate, legs in leggings/boots; Tung's log fills the head and body
together). Held items sit in the skin's hands; capes, mob heads, stuck arrows and parrots are hidden.

`src/stubs` holds compile-only copies of the few Mod Menu and Simple Voice Chat API interfaces the mod implements;
they are excluded from the jar (the real ones come from those mods).
