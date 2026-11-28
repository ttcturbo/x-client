package com.xclienthud;

import java.awt.Color;
import java.awt.FontMetrics;
import java.awt.Graphics2D;
import java.awt.RenderingHints;
import java.awt.image.BufferedImage;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;

public final class GameFont {
   public static final String DEFAULT_ID = "minecraft";
   private static final String PACK_FOLDER = "X-Client-Font";
   private static final String PACK_ENTRY = "file/X-Client-Font";
   private static final String[][] CATALOG = new String[][]{
      {"minecraft", "Minecraft", "", "vanilla"},
      {"unicode", "Unicode", "", "unicode"},
      {"puffy", "Puffy Pixel", "puffy_pixel.ttf", "bundled"},
      {"segoe", "Segoe UI", "segoeui.ttf", "windows"},
      {"arial", "Arial", "arial.ttf", "windows"},
      {"verdana", "Verdana", "verdana.ttf", "windows"},
      {"tahoma", "Tahoma", "tahoma.ttf", "windows"},
      {"georgia", "Georgia", "georgia.ttf", "windows"},
      {"consolas", "Consolas", "consola.ttf", "windows"},
      {"comic", "Comic", "comic.ttf", "windows"},
      {"impact", "Impact", "impact.ttf", "windows"}
   };
   private static final String[] PIXEL_CHAR_ROWS = new String[]{
      pixelControlRow(),
      " !\"#$%&'()*+,-./",
      "0123456789:;<=>?",
      "@ABCDEFGHIJKLMNO",
      " PQRSTUVWXYZ[\\]^_",
      "`abcdefghijklmno",
      " pqrstuvwxyz{|}~",
      "¦ÇüéâäàåçêëèïîìÄÅ",
      "ÉæÆôöòûùÿÖÜø£Ø×ƒ",
      "áíóúñÑªº¿®¬½¼¡«»",
      "░▒▓│┤╡╢╖╕╣║╗╝╜╛┐",
      "└┴┬├─┼╞╟╚╔╝╣╦╩╬╠",
      "═╬╧╨╤╥╙╘╒╓╫╪┘┌",
      "█▄▌▐▀αßΓπΣσµτΦΘΩ",
      "δ∞φε∩≡±≥≤⌠⌡÷≈°∙·",
      "√ⁿ²■ "
   };
   private static final Map<String, List<GameFont.Span>> PREVIEW_CACHE = new HashMap<>();

   private GameFont() {
   }

   public static List<GameFont.Option> list() {
      List<GameFont.Option> out = new ArrayList<>();

      for (String[] row : CATALOG) {
         boolean bundled = "bundled".equals(row[3]);
         boolean avail = row[2].isEmpty() || bundled || Files.isRegularFile(windowsFont(row[2]));
         if (bundled) {
            String png = row[2].replace(".ttf", ".png");
            avail = GameFont.class.getResource("/assets/xclienthud/font/" + row[2]) != null
               || GameFont.class.getResource("/assets/xclienthud/font/" + png) != null
               || Files.isRegularFile(bundledAssetFile(row[2]))
               || Files.isRegularFile(bundledAssetFile(png));
         }

         out.add(new GameFont.Option(row[0], row[1], row[2], avail, bundled));
      }

      return out;
   }

   public static String currentId() {
      try {
         Path file = ModMenuPrefs.xclientDir().resolve("game-font.json");
         if (!Files.isRegularFile(file)) {
            return "minecraft";
         }

         Matcher m = Pattern.compile("\"id\"\\s*:\\s*\"([^\"]+)\"").matcher(Files.readString(file, StandardCharsets.UTF_8));
         if (m.find()) {
            return m.group(1);
         }
      } catch (Exception var2) {
      }

      return "minecraft";
   }

   public static String apply(String id) {
      GameFont.Option opt = null;

      for (GameFont.Option o : list()) {
         if (o.id.equals(id) && o.available) {
            opt = o;
            break;
         }
      }

      if (opt == null) {
         return "Font not available.";
      }

      Path gameDir = ModMenuPrefs.xclientDir();

      try {
         if (!"minecraft".equals(opt.id) && !"unicode".equals(opt.id)) {
            if (opt.bundled) {
               if (!Files.isRegularFile(bundledBitmapFile(opt.file))) {
                  return opt.title + " is not available.";
               }
            } else if (!Files.isRegularFile(fontSource(opt))) {
               return opt.title + " is not available.";
            }

            writePack(gameDir, opt);
            writeOptions(gameDir, true, false);
         } else {
            deletePack(gameDir);
            writeOptions(gameDir, false, "unicode".equals(opt.id));
         }

         Files.writeString(
            gameDir.resolve("game-font.json"), "{\"id\":\"" + opt.id + "\",\"updatedAt\":" + System.currentTimeMillis() + "}", StandardCharsets.UTF_8
         );
         Files.writeString(
            gameDir.resolve("totem-reload.json"), "{\"updatedAt\":" + System.currentTimeMillis() + ",\"reason\":\"font\"}", StandardCharsets.UTF_8
         );
      } catch (Exception e) {
         return "Could not apply font.";
      }

      return opt.title + " applied. F3+T if chat does not refresh.";
   }

   private static Path windowsFont(String file) {
      String windir = System.getenv("WINDIR");
      if (windir == null || windir.isBlank()) {
         windir = "C:\\Windows";
      }

      return Path.of(windir, "Fonts", file);
   }

   private static Path fontSource(GameFont.Option opt) {
      return opt.bundled ? bundledAssetFile(opt.file) : windowsFont(opt.file);
   }

   private static Path bundledBitmapFile(String ttfFile) {
      return bundledAssetFile(ttfFile.replace(".ttf", ".png"));
   }

   private static String pixelControlRow() {
      char[] chars = new char[16];

      for (int i = 0; i < 16; i++) {
         chars[i] = (char)i;
      }

      return new String(chars);
   }

   private static String pixelDefaultJson(String pngFile) {
      StringBuilder chars = new StringBuilder("[");

      for (int i = 0; i < PIXEL_CHAR_ROWS.length; i++) {
         if (i > 0) {
            chars.append(',');
         }

         chars.append('"');

         for (int j = 0; j < PIXEL_CHAR_ROWS[i].length(); j++) {
            char c = PIXEL_CHAR_ROWS[i].charAt(j);
            if (c == '\\' || c == '"') {
               chars.append('\\');
            }

            if (c < ' ') {
               chars.append(String.format("\\u%04x", Integer.valueOf(c)));
            } else {
               chars.append(c);
            }
         }

         chars.append('"');
      }

      chars.append(']');
      return "{\n  \"providers\": [\n    { \"type\": \"bitmap\", \"file\": \"xclienthud:font/x_mark.png\", \"ascent\": 8, \"height\": 8, \"chars\": [\"\\uE000\"] },\n    { \"type\": \"reference\", \"id\": \"minecraft:include/space\" },\n    { \"type\": \"bitmap\", \"file\": \"xclientfont:%s\", \"ascent\": 7, \"height\": 8, \"chars\": %s },\n    { \"type\": \"reference\", \"id\": \"minecraft:include/unifont\" }\n  ]\n}\n"
         .formatted(pngFile, chars);
   }

   private static Path bundledAssetFile(String file) {
      Path cache = ModMenuPrefs.xclientDir().resolve("cache").resolve("fonts").resolve(file);

      try {
         if (!Files.isRegularFile(cache) || Files.size(cache) < 64L) {
            try (InputStream in = GameFont.class.getResourceAsStream("/assets/xclienthud/font/" + file)) {
               if (in != null) {
                  Files.createDirectories(cache.getParent());
                  Files.copy(in, cache, StandardCopyOption.REPLACE_EXISTING);
               }
            }
         }
      } catch (Exception var7) {
      }

      return cache;
   }

   private static void deletePack(Path gameDir) {
      try {
         Path dir = gameDir.resolve("resourcepacks").resolve("X-Client-Font");
         if (Files.exists(dir)) {
            Files.walk(dir).sorted((a, b) -> b.getNameCount() - a.getNameCount()).forEach(p -> {
               try {
                  Files.deleteIfExists(p);
               } catch (Exception var2x) {
               }
            });
         }
      } catch (Exception var2) {
      }
   }

   private static void writePack(Path gameDir, GameFont.Option opt) throws Exception {
      Path dir = gameDir.resolve("resourcepacks").resolve("X-Client-Font");
      Path fontDir = dir.resolve("assets").resolve("xclientfont").resolve("font");
      Path mcFont = dir.resolve("assets").resolve("minecraft").resolve("font");
      Files.createDirectories(fontDir);
      Files.createDirectories(mcFont);
      Files.writeString(
         dir.resolve("pack.mcmeta"),
         "{\n  \"pack\": {\n    \"pack_format\": 64,\n    \"min_format\": 15,\n    \"max_format\": 99,\n    \"supported_formats\": { \"min_inclusive\": 15, \"max_inclusive\": 99 },\n    \"description\": \"X Client font\"\n  }\n}\n",
         StandardCharsets.UTF_8
      );
      boolean pixel = opt.bundled;
      if (pixel) {
         String pngName = opt.file.replace(".ttf", ".png");
         Files.copy(bundledBitmapFile(opt.file), fontDir.resolve(pngName), StandardCopyOption.REPLACE_EXISTING);
         Files.writeString(mcFont.resolve("default.json"), pixelDefaultJson(pngName), StandardCharsets.UTF_8);
      } else {
         Files.copy(fontSource(opt), fontDir.resolve("game.ttf"), StandardCopyOption.REPLACE_EXISTING);
         Files.writeString(
            mcFont.resolve("default.json"),
            "{\n  \"providers\": [\n    { \"type\": \"bitmap\", \"file\": \"xclienthud:font/x_mark.png\", \"ascent\": 8, \"height\": 8, \"chars\": [\"\\uE000\"] },\n    { \"type\": \"reference\", \"id\": \"minecraft:include/space\" },\n    { \"type\": \"ttf\", \"file\": \"xclientfont:game.ttf\", \"shift\": [0, 0.5], \"size\": 11.0, \"oversample\": 4.0, \"skip\": \"\" },\n    { \"type\": \"reference\", \"id\": \"minecraft:include/unifont\" }\n  ]\n}\n",
            StandardCharsets.UTF_8
         );
      }
   }

   private static void writeOptions(Path gameDir, boolean enablePack, boolean unicode) throws Exception {
      Path file = gameDir.resolve("options.txt");
      String text = Files.isRegularFile(file) ? Files.readString(file, StandardCharsets.UTF_8) : "";
      text = upsertPacks(text, enablePack);
      text = setLine(text, "forceUnicodeFont", unicode ? "true" : "false");
      if (!text.endsWith("\n")) {
         text = text + "\n";
      }

      Files.writeString(file, text, StandardCharsets.UTF_8);
   }

   private static String upsertPacks(String text, boolean enable) {
      Pattern re = Pattern.compile("^resourcePacks:(.*)$", 8);
      Matcher m = re.matcher(text);
      List<String> arr = new ArrayList<>();
      if (m.find()) {
         String raw = m.group(1).trim();
         Matcher q = Pattern.compile("\"([^\"]+)\"").matcher(raw);

         while (q.find()) {
            String v = q.group(1);
            arr.add(v);
         }
      }

      // Keep the player's pack order: leave the pack where it is if it's already selected.
      if (enable && !arr.contains("file/X-Client-Font")) {
         arr.add("file/X-Client-Font");
      } else if (!enable) {
         arr.remove("file/X-Client-Font");
      }

      if (!arr.contains("vanilla")) {
         arr.add(0, "vanilla");
      }

      StringBuilder json = new StringBuilder("[");

      for (int i = 0; i < arr.size(); i++) {
         if (i > 0) {
            json.append(",");
         }

         json.append('"').append(arr.get(i)).append('"');
      }

      json.append(']');
      String line = "resourcePacks:" + json;
      return !m.find(0) && !re.matcher(text).find() ? text.trim() + "\n" + line + "\n" : re.matcher(text).replaceFirst(Matcher.quoteReplacement(line));
   }

   private static String setLine(String text, String key, String value) {
      Pattern re = Pattern.compile("^" + Pattern.quote(key) + ":.*$", 8);
      String line = key + ":" + value;
      return re.matcher(text).find() ? re.matcher(text).replaceFirst(Matcher.quoteReplacement(line)) : text.trim() + "\n" + line + "\n";
   }

   public static String titleOf(String id) {
      for (GameFont.Option o : list()) {
         if (o.id.equals(id)) {
            return o.title;
         }
      }

      return id;
   }

   public static void drawPreviewA(GuiGraphicsExtractor g, Font hudFont, GameFont.Option opt, int x, int y, int size, int color) {
      if (opt != null && opt.file != null && !opt.file.isBlank()) {
         List<GameFont.Span> spans = PREVIEW_CACHE.computeIfAbsent(opt.id + ":" + size, k -> rasterizeA(opt, size, color));
         if (spans.isEmpty()) {
            g.text(hudFont, "A", x + 8, y + 10, color, false);
         } else {
            for (GameFont.Span s : spans) {
               g.fill(x + s.x, y + s.y, x + s.x + s.w, y + s.y + 1, s.argb);
            }
         }
      } else {
         String letter = "A";
         int tw = hudFont.width(letter);
         g.text(hudFont, letter, x + Math.max(0, (size - tw) / 2), y + Math.max(0, (size - 9) / 2) + 1, color, false);
      }
   }

   private static List<GameFont.Span> rasterizeA(GameFont.Option opt, int size, int color) {
      List<GameFont.Span> spans = new ArrayList<>();

      try {
         java.awt.Font base = java.awt.Font.createFont(0, fontSource(opt).toFile());
         java.awt.Font face = base.deriveFont(0, size * 0.72F);
         BufferedImage img = new BufferedImage(size, size, 2);
         Graphics2D gfx = img.createGraphics();
         gfx.setRenderingHint(RenderingHints.KEY_ANTIALIASING, RenderingHints.VALUE_ANTIALIAS_ON);
         gfx.setRenderingHint(RenderingHints.KEY_TEXT_ANTIALIASING, RenderingHints.VALUE_TEXT_ANTIALIAS_ON);
         gfx.setFont(face);
         gfx.setColor(Color.WHITE);
         FontMetrics fm = gfx.getFontMetrics();
         int tw = fm.charWidth('A');
         int tx = Math.max(0, (size - tw) / 2);
         int ty = Math.max(fm.getAscent(), (size + fm.getAscent() - fm.getDescent()) / 2);
         gfx.drawString("A", tx, ty);
         gfx.dispose();
         int rgb = color & 16777215;

         for (int row = 0; row < size; row++) {
            int runStart = -1;
            int runAlpha = 0;

            for (int col = 0; col <= size; col++) {
               int a = col < size ? img.getRGB(col, row) >>> 24 & 0xFF : 0;
               if (a > 18) {
                  if (runStart < 0) {
                     runStart = col;
                     runAlpha = a;
                  } else {
                     runAlpha = Math.max(runAlpha, a);
                  }
               } else if (runStart >= 0) {
                  spans.add(new GameFont.Span(runStart, row, col - runStart, runAlpha << 24 | rgb));
                  runStart = -1;
               }
            }
         }
      } catch (Exception var18) {
      }

      return spans;
   }

   public record Option(String id, String title, String file, boolean available, boolean bundled) {
   }

   private record Span(int x, int y, int w, int argb) {
   }
}
