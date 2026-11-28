package com.xclienthud;

import java.awt.Desktop;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.stream.Stream;
import net.minecraft.client.Minecraft;
import net.minecraft.resources.Identifier;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.sounds.SoundSource;
import net.minecraft.world.level.Level;

public final class CrystalSounds {
   public static final Identifier POP_ID = Identifier.fromNamespaceAndPath("xclienthud", "crystal_pop");
   public static final Identifier ANCHOR_POP_ID = Identifier.fromNamespaceAndPath("xclienthud", "anchor_pop");
   public static final Identifier ANCHOR_CHARGE_ID = Identifier.fromNamespaceAndPath("xclienthud", "anchor_charge");
   public static final Identifier POP_CLASSIC_ID = Identifier.fromNamespaceAndPath("xclienthud", "crystal_pop_classic");
   public static final Identifier ANCHOR_POP_CLASSIC_ID = Identifier.fromNamespaceAndPath("xclienthud", "anchor_pop_classic");
   public static final Identifier ANCHOR_CHARGE_CLASSIC_ID = Identifier.fromNamespaceAndPath("xclienthud", "anchor_charge_classic");
   /** Heard this far away no matter the volume setting (volume above 1 would only stretch the range). */
   private static final float RANGE = 48.0F;
   private static final String PACK_FOLDER = "X-Client-Crystal";
   private static final String PACK_ENTRY = "file/X-Client-Crystal";

   private CrystalSounds() {
   }

   public static Path soundsDir() {
      return ModMenuPrefs.xclientDir().resolve("crystal").resolve("sounds");
   }

   private static boolean classic() {
      return "classic".equals(ModMenuPrefs.crystalSound());
   }

   public static SoundEvent popEvent() {
      return SoundEvent.createFixedRangeEvent(classic() ? POP_CLASSIC_ID : POP_ID, RANGE);
   }

   public static SoundEvent anchorPopEvent() {
      return SoundEvent.createFixedRangeEvent(classic() ? ANCHOR_POP_CLASSIC_ID : ANCHOR_POP_ID, RANGE);
   }

   public static SoundEvent anchorChargeEvent() {
      return SoundEvent.createFixedRangeEvent(classic() ? ANCHOR_CHARGE_CLASSIC_ID : ANCHOR_CHARGE_ID, RANGE);
   }

   public static float volume() {
      return ModMenuPrefs.crystalVolume() / 100.0F;
   }

   public static float pitch() {
      return ModMenuPrefs.crystalPitch() / 100.0F;
   }

   /**
    * What to do with a crystal / anchor sound: "xclient" (play ours), "vanilla" (leave it) or "mute".
    * Off module or the Vanilla style means vanilla for both.
    */
   public static String mode(String kind) {
      if (!ModMenuPrefs.on("crystal")) {
         return "vanilla";
      }
      String m = ModMenuPrefs.popFor(kind);
      if ("xclient".equals(m) && "vanilla".equals(ModMenuPrefs.crystalSound())) {
         return "vanilla";
      }
      return m;
   }

   public static List<String> customFiles() {
      List<String> names = new ArrayList<>();
      Path dir = soundsDir();
      if (!Files.isDirectory(dir)) {
         return names;
      }

      try (Stream<Path> stream = Files.list(dir)) {
         stream.filter(p -> {
            String n = p.getFileName().toString().toLowerCase(Locale.ROOT);
            return Files.isRegularFile(p) && n.endsWith(".ogg");
         }).sorted().forEach(p -> names.add(p.getFileName().toString()));
      } catch (Exception var7) {
      }

      return names;
   }

   public static void ensureFolder() {
      try {
         Files.createDirectories(soundsDir());
         Path readme = soundsDir().resolve("README.txt");
         if (!Files.exists(readme)) {
            Files.writeString(readme, "Drop .ogg files here, then pick them in Crystal settings (Right Shift → Visuals → Crystal).\n", StandardCharsets.UTF_8);
         }
      } catch (Exception var1) {
      }
   }

   public static void openFolder() {
      ensureFolder();

      try {
         Desktop.getDesktop().open(soundsDir().toFile());
      } catch (Exception var1) {
      }
   }

   public static void play(Level level, double x, double y, double z) {
      if (level != null) {
         float pitch = pitch() * (0.96F + level.getRandom().nextFloat() * 0.08F);
         level.playLocalSound(x, y, z, popEvent(), SoundSource.BLOCKS, volume(), pitch, false);
      }
   }

   public static void playAnchor(Level level, double x, double y, double z) {
      if (level != null) {
         float pitch = pitch() * (0.96F + level.getRandom().nextFloat() * 0.08F);
         level.playLocalSound(x, y, z, anchorPopEvent(), SoundSource.BLOCKS, volume(), pitch, false);
      }
   }

   public static String applyCustom(String fileName) {
      ensureFolder();
      if (fileName != null && !fileName.isBlank()) {
         Path src = soundsDir().resolve(fileName).normalize();
         if (src.startsWith(soundsDir().normalize()) && Files.isRegularFile(src)) {
            try {
               writePack(src);
               writeOptions(true);
               ModMenuPrefs.setCrystalSound("custom", fileName);
               reloadPacks();
               return "Using " + fileName + ".";
            } catch (Exception e) {
               return "Could not apply custom sound.";
            }
         } else {
            return "Sound file not found.";
         }
      } else {
         return clearOverride();
      }
   }

   public static String useBubble() {
      return useStyle("soft", "Soft pops.");
   }

   public static String useClassic() {
      return useStyle("classic", "Classic bubble pops.");
   }

   private static String useStyle(String style, String message) {
      try {
         writeOptions(false);
         ModMenuPrefs.setCrystalSound(style, "");
         reloadPacks();
      } catch (Exception e) {
         ModMenuPrefs.setCrystalSound(style, "");
      }
      return message;
   }

   public static String useVanilla() {
      try {
         writeOptions(false);
         ModMenuPrefs.setCrystalSound("vanilla", "");
         reloadPacks();
         return "Vanilla explode sound.";
      } catch (Exception e) {
         ModMenuPrefs.setCrystalSound("vanilla", "");
         return "Vanilla explode sound.";
      }
   }

   private static String clearOverride() {
      return useBubble();
   }

   private static void writePack(Path ogg) throws Exception {
      Path dir = ModMenuPrefs.xclientDir().resolve("resourcepacks").resolve("X-Client-Crystal");
      Path assets = dir.resolve("assets").resolve("xclienthud").resolve("sounds");
      Files.createDirectories(assets);
      Files.writeString(
         dir.resolve("pack.mcmeta"),
         "{\n  \"pack\": {\n    \"pack_format\": 64,\n    \"description\": \"X Client crystal pop sound\"\n  }\n}\n",
         StandardCharsets.UTF_8
      );
      Files.writeString(
         dir.resolve("assets").resolve("xclienthud").resolve("sounds.json"),
         "{\n  \"crystal_pop\": {\n    \"replace\": true,\n    \"sounds\": [\n      { \"name\": \"xclienthud:crystal_pop\", \"volume\": 1.0 }\n    ]\n  }\n}\n",
         StandardCharsets.UTF_8
      );
      Files.copy(ogg, assets.resolve("crystal_pop.ogg"), StandardCopyOption.REPLACE_EXISTING);
   }

   private static void writeOptions(boolean enablePack) throws Exception {
      Path file = ModMenuPrefs.xclientDir().resolve("options.txt");
      String text = Files.isRegularFile(file) ? Files.readString(file, StandardCharsets.UTF_8) : "";
      Pattern re = Pattern.compile("^resourcePacks:(.*)$", 8);
      Matcher m = re.matcher(text);
      List<String> arr = new ArrayList<>();
      if (m.find()) {
         Matcher q = Pattern.compile("\"([^\"]+)\"").matcher(m.group(1).trim());

         while (q.find()) {
            String v = q.group(1);
            arr.add(v);
         }
      }

      // Keep the player's pack order: leave the pack where it is if it's already selected.
      if (enablePack && !arr.contains("file/X-Client-Crystal")) {
         arr.add("file/X-Client-Crystal");
      } else if (!enablePack) {
         arr.remove("file/X-Client-Crystal");
      }

      if (!arr.contains("vanilla")) {
         arr.add(0, "vanilla");
      }

      StringBuilder json = new StringBuilder("[");

      for (int i = 0; i < arr.size(); i++) {
         if (i > 0) {
            json.append(',');
         }

         json.append('"').append(arr.get(i)).append('"');
      }

      json.append(']');
      String line = "resourcePacks:" + json;
      if (re.matcher(text).find()) {
         text = re.matcher(text).replaceFirst(Matcher.quoteReplacement(line));
      } else {
         text = text.trim() + "\n" + line + "\n";
      }

      if (!text.endsWith("\n")) {
         text = text + "\n";
      }

      Files.writeString(file, text, StandardCharsets.UTF_8);
   }

   private static void reloadPacks() {
      try {
         Files.writeString(
            ModMenuPrefs.xclientDir().resolve("totem-reload.json"),
            "{\"updatedAt\":" + System.currentTimeMillis() + ",\"reason\":\"crystal\"}",
            StandardCharsets.UTF_8
         );
      } catch (Exception var3) {
      }

      Minecraft mc = Minecraft.getInstance();
      if (mc != null) {
         try {
            mc.reloadResourcePacks();
         } catch (Throwable var2) {
         }
      }
   }
}
