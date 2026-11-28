package com.xclienthud;

import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.resources.Identifier;
import org.joml.Matrix3x2fStack;

public final class MenuIcons {
   public static final Identifier ATLAS = Identifier.fromNamespaceAndPath("xclienthud", "textures/gui/menu_icons.png");
   public static final int CELL = 64;
   public static final int ATLAS_W = 512;
   public static final int ATLAS_H = 448;
   public static final int COLS = 8;
   private static final String[] ORDER = new String[]{
      "fps",
      "armor",
      "keystrokes",
      "compass",
      "clock",
      "session",
      "coords",
      "ping",
      "potions",
      "crosshair",
      "direction",
      "waypoints",
      "death_waypoints",
      "font",
      "settings",
      "all",
      "hud",
      "gear",
      "close",
      "record",
      "edit",
      "tab_all",
      "tab_hud",
      "tab_waypoints",
      "tab_fonts",
      "tab_settings",
      "tab_visuals",
      "chat_keys",
      "fullbright",
      "slow_swing",
      "motionBlur",
      "toggle_sprint",
      "hide_health",
      "hide_hunger",
      "always_day",
      "always_night",
      "memory",
      "crystal",
      "shaders",
      "search",
      "saturation",
      "reach",
      "combo",
      "speed",
      "server",
      "day",
      "no_hurt_cam",
      "clear_weather",
      "no_fov_effects",
      "items",
      "cooldowns",
      "target",
      "totem_pops",
      "pearl_timer",
      "pack",
      "food"
   };

   private MenuIcons() {
   }

   /** Smooth line icons (scripts/menu-icons): 128px cells, 8 per row, linear filtering. */
   public static final Identifier SMOOTH = Identifier.fromNamespaceAndPath("xclienthud", "textures/gui/menu_icons_smooth.png");
   private static final int SMOOTH_CELL = 128;
   private static java.util.Map<String, Integer> smoothIndex;

   private static java.util.Map<String, Integer> smoothIndex() {
      if (smoothIndex == null) {
         java.util.Map<String, Integer> m = new java.util.HashMap<>();
         try (java.io.InputStream in = MenuIcons.class.getResourceAsStream("/assets/xclienthud/textures/gui/menu_icons_smooth.txt")) {
            if (in != null) {
               String[] ids = new String(in.readAllBytes(), java.nio.charset.StandardCharsets.UTF_8).split("\\R");
               for (int i = 0; i < ids.length; i++) {
                  if (!ids[i].isBlank()) {
                     m.put(ids[i].trim(), i);
                  }
               }
            }
         } catch (Exception e) {
            XClientHudClient.LOGGER.debug("Smooth icons: {}", e.toString());
         }
         smoothIndex = m;
      }
      return smoothIndex;
   }

   private static boolean drawSmooth(GuiGraphicsExtractor g, String id, int x, int y, int size) {
      Integer i = smoothIndex().get(id);
      if (i == null || size <= 0) {
         return false;
      }
      int count = smoothIndex().size();
      int rows = (count + 7) / 8;
      int alpha = Math.round((float)ModMenuPrefs.iconOpacity() * 255.0F);
      Matrix3x2fStack pose = g.pose();
      pose.pushMatrix();
      pose.translate(x, y);
      float s = size / (float)SMOOTH_CELL;
      pose.scale(s, s);
      g.blit(RenderPipelines.GUI_TEXTURED, SMOOTH, 0, 0, (float)(i % 8 * SMOOTH_CELL), (float)(i / 8 * SMOOTH_CELL),
         SMOOTH_CELL, SMOOTH_CELL, SMOOTH_CELL * 8, SMOOTH_CELL * rows, alpha << 24 | tint);
      pose.popMatrix();
      return true;
   }

   /** RGB the icons are drawn in; white unless a caller tints them (e.g. dark on a light selected tab). */
   private static int tint = 0xFFFFFF;

   /** Draws an icon in the given RGB color (0xRRGGBB) instead of white. */
   public static void draw(GuiGraphicsExtractor g, String id, int x, int y, int size, int rgb) {
      int prev = tint;
      tint = rgb & 0xFFFFFF;
      try {
         draw(g, id, x, y, size);
      } finally {
         tint = prev;
      }
   }

   public static void draw(GuiGraphicsExtractor g, String id, int x, int y, int size) {
      if (drawSmooth(g, id, x, y, size)) {
         return;
      }
      if ("inventory_logo".equals(id)) {
         drawLogo(g, x + size / 8, y + size / 8, size - size / 4);
         return;
      }
      if ("media_player".equals(id)) {
         drawPlay(g, x, y, size);
         return;
      }
      String[] pixels = PIXEL_ICONS.get(id);
      if (pixels != null) {
         drawPixels(g, pixels, x, y, size);
         return;
      }

      int i = index(id);
      if (i >= 0 && size > 0) {
         int u = i % 8 * 64;
         int v = i / 8 * 64;

         try {
            Matrix3x2fStack pose = g.pose();
            pose.pushMatrix();
            pose.translate(x, y);
            float s = size / 64.0F;
            pose.scale(s, s);
            int alpha = Math.round((float)ModMenuPrefs.iconOpacity() * 255.0F);
            g.blit(RenderPipelines.GUI_TEXTURED, ATLAS, 0, 0, u, v, 64, 64, ATLAS_W, ATLAS_H, alpha << 24 | tint);
            pose.popMatrix();
         } catch (Throwable var10) {
         }
      }
   }

   /** 16x16 icons not in the atlas, drawn in the atlas's style: white pixels with a soft shadow down-right. */
   /** id, rows, id, rows... (Map.of stops at 10 entries). */
   private static java.util.Map<String, String[]> icons(Object... kv) {
      java.util.Map<String, String[]> m = new java.util.HashMap<>();
      for (int i = 0; i + 1 < kv.length; i += 2) {
         m.put((String)kv[i], (String[])kv[i + 1]);
      }
      return java.util.Map.copyOf(m);
   }

   private static final java.util.Map<String, String[]> PIXEL_ICONS = icons(
      "crystal_optimizer", new String[]{
         "................",
         ".........##.....",
         "........####....",
         ".......##..##...",
         "......##....##..",
         "##...##..##..##.",
         ".....#..####..#.",
         "###..##..##..##.",
         "......##....##..",
         "##.....##..##...",
         "........####....",
         ".........##.....",
         "................",
         "................",
         "................",
         "................"
      },
      "zoom", new String[]{
         "................",
         ".....#####......",
         "...##.....##....",
         "..#.........#...",
         "..#....#....#...",
         ".#.....#.....#..",
         ".#...#####...#..",
         ".#.....#.....#..",
         "..#....#....#...",
         "..#.........#...",
         "...##.....###...",
         ".....#####.###..",
         "............###.",
         ".............###",
         "..............##",
         "................"
      },
      "hit_color", new String[]{
         "................",
         ".......##.......",
         "......####......",
         ".....##..##.....",
         "....##....##....",
         "...##......##...",
         "..##..####..##..",
         "..#..######..#..",
         "..#..######..#..",
         "..##..####..##..",
         "...##......##...",
         "....##....##....",
         ".....######.....",
         "................",
         "................",
         "................"
      },
      "clear_water", new String[]{
         "................",
         ".......#........",
         "......###.......",
         ".....##.##......",
         "....##...##.....",
         "...##.....##....",
         "...#.......#....",
         "..##.......##...",
         "..#..#......#...",
         "..#..#......#...",
         "..##..#....##...",
         "...#.......#....",
         "...##.....##....",
         "....#######.....",
         "................",
         "................"
      },
      "no_vignette", new String[]{
         "################",
         "##............##",
         "#..............#",
         "#..............#",
         "#....######....#",
         "#....#....#....#",
         "#....#....#....#",
         "#....#....#....#",
         "#....#....#....#",
         "#....######....#",
         "#..............#",
         "#..............#",
         "#..............#",
         "##............##",
         "################",
         "................"
      },
      "chunk_borders", new String[]{
         "................",
         ".#....#....#....",
         ".#....#....#....",
         ".############...",
         ".#....#....#....",
         ".#....#....#....",
         ".#....#....#....",
         ".############...",
         ".#....#....#....",
         ".#....#....#....",
         ".#....#....#....",
         ".############...",
         ".#....#....#....",
         ".#....#....#....",
         "................",
         "................"
      },
      "hitboxes", new String[]{
         "................",
         "...##########...",
         "...#........#...",
         "...#...##...#...",
         "...#..####..#...",
         "...#...##...#...",
         "...#..####..#...",
         "...#.######.#...",
         "...#.#.##.#.#...",
         "...#...##...#...",
         "...#..#..#..#...",
         "...#..#..#..#...",
         "...#..#..#..#...",
         "...##########...",
         "................",
         "................"
      },
      "low_fire", new String[]{
         "................",
         "................",
         "................",
         "................",
         "................",
         "................",
         ".......#........",
         "......##....#...",
         "..#...###..##...",
         "..##.#####.##...",
         "..##########....",
         "..###.###.###...",
         "...##..#..##....",
         "....#######.....",
         "################",
         "................"
      },
      "toggle_sneak", new String[]{
         "................",
         ".......##.......",
         ".......##.......",
         "................",
         "......####......",
         ".....##..##.....",
         ".....#....#.....",
         "......####......",
         ".....##..##.....",
         "....##....##....",
         "................",
         "..############..",
         ".#...........##.",
         ".#..######...##.",
         "..############..",
         "................"
      },
      "freelook", new String[]{
         "................",
         "................",
         ".....######.....",
         "...##......##...",
         "..#....##....#..",
         ".#....####....#.",
         "#....##..##....#",
         "#....#....#....#",
         "#....##..##....#",
         ".#....####....#.",
         "..#....##....#..",
         "...##......##...",
         ".....######.....",
         "................",
         "................",
         "................"
      },
      "no_fog", new String[]{
         "................",
         "..##########....",
         "................",
         "....##########..",
         "................",
         "..##########....",
         "................",
         "....##########..",
         "................",
         "..##########....",
         "................",
         "##............##",
         ".##..........##.",
         "..##........##..",
         "...##########...",
         "................"
      },
      "no_hand_dip", new String[]{
         "................",
         "..........##....",
         ".........####...",
         "........######..",
         ".......#######..",
         "......#######...",
         ".....#######....",
         "....#######.....",
         "...######.......",
         "..#####.........",
         "..####..........",
         "..###...........",
         "...#............",
         "................",
         "################",
         "................"
      },
      "block_outline", new String[]{
         "................",
         "..############..",
         "..#..........#..",
         "..#..........#..",
         "..#..........#..",
         "..#..........#..",
         "..#..........#..",
         "..#..........#..",
         "..#..........#..",
         "..#..........#..",
         "..#..........#..",
         "..#..........#..",
         "..#..........#..",
         "..############..",
         "................",
         "................"
      },
      "biome", new String[]{
         "................",
         "..........#.....",
         ".........###....",
         "........#####...",
         ".......#######..",
         "....#.....#.....",
         "...###....#.....",
         "..#####...#.....",
         ".#######.......#",
         "....#.........##",
         "....#........###",
         "############....",
         "................",
         "################",
         "................",
         "................"
      },
      "tnt_countdown", new String[]{
         "................",
         ".......##.......",
         "......#..#......",
         ".....#....#.....",
         "..############..",
         "..#..........#..",
         "..#.###.#..#.#..",
         "..#..#..##.#.#..",
         "..#..#..#.##.#..",
         "..#..#..#..#.#..",
         "..#..........#..",
         "..############..",
         "................",
         "................",
         "................",
         "................"
      },
      "low_health_warning", new String[]{
         "################",
         "#..............#",
         "#..##....##....#",
         "#.####..####...#",
         "#.##########...#",
         "#.##########...#",
         "#..########....#",
         "#...######.....#",
         "#....####......#",
         "#.....##.......#",
         "#..............#",
         "#..............#",
         "#..............#",
         "#..............#",
         "################",
         "................"
      },
      "no_water_overlay", new String[]{
         "................",
         "................",
         ".##..##..##..##.",
         "#..##..##..##..#",
         "................",
         ".##..##..##..##.",
         "#..##..##..##..#",
         "................",
         ".##..##..##..##.",
         "#..##..##..##..#",
         "................",
         "..##........##..",
         "...##......##...",
         "....########....",
         "................",
         "................"
      },
      "particle_limiter", new String[]{
         "................",
         "..#.......#.....",
         ".###.....###....",
         "..#.......#.....",
         ".......#........",
         "......###.......",
         ".......#........",
         "..#.........#...",
         ".###.......###..",
         "..#.........#...",
         "................",
         "..############..",
         "..#..........#..",
         "..############..",
         "................",
         "................"
      },
      "cps", new String[]{
         "................",
         ".....######.....",
         "....#..##..#....",
         "....#..##..#....",
         "....#..##..#....",
         "....########....",
         "....#......#....",
         "....#......#....",
         "....#......#....",
         ".....######.....",
         "................",
         ".#..#.....#..#..",
         "..##.......##...",
         ".#..#.....#..#..",
         "................",
         "................"
      },
      "pot_counter", new String[]{
         "................",
         "......####......",
         ".......##.......",
         ".......##.......",
         "......#..#......",
         ".....#....#.....",
         "....#......#....",
         "....#.####.#....",
         "....#######.....",
         "....########....",
         ".....######.....",
         "................",
         ".#.#.###.###....",
         ".###.#.#..#.....",
         ".#.#.###..#.....",
         "................"
      },
      "inventory", new String[]{
         "................",
         ".##############.",
         ".#....#....#..#.",
         ".#....#....#..#.",
         ".##############.",
         ".#....#....#..#.",
         ".#....#....#..#.",
         ".##############.",
         ".#....#....#..#.",
         ".#....#....#..#.",
         ".##############.",
         "................",
         "................",
         "................",
         "................",
         "................"
      },
      "hide_boss_bars", new String[]{
         "................",
         "..############..",
         "..#.......####..",
         "..############..",
         "................",
         "................",
         ".##..........##.",
         "..##........##..",
         "...##......##...",
         "....##....##....",
         ".....##..##.....",
         "......####......",
         ".....##..##.....",
         "....##....##....",
         "................",
         "................"
      },
      "hide_scoreboard", new String[]{
         "................",
         ".........######.",
         ".........#....#.",
         ".........#.##.#.",
         ".........#....#.",
         ".........#.##.#.",
         ".........######.",
         "................",
         ".##.......##....",
         "..##.....##.....",
         "...##...##......",
         "....##.##.......",
         ".....###........",
         "....##.##.......",
         "...##...##......",
         "................"
      },
      "hide_titles", new String[]{
         "................",
         "..############..",
         "..############..",
         ".......##.......",
         ".......##.......",
         ".......##.......",
         ".......##.......",
         "................",
         ".##..........##.",
         "..##........##..",
         "...##......##...",
         "....##....##....",
         ".....######.....",
         "................",
         "................",
         "................"
      },
      "flight_speed", new String[]{
         "................",
         "......#.........",
         ".....###........",
         "....#####.......",
         ".......##.......",
         "..###...##......",
         ".#####...##.....",
         "....##....##....",
         ".....##....##...",
         "......##....#...",
         ".......##.......",
         "........##......",
         ".........##.....",
         "..........##....",
         "................",
         "................"
      },
      "chat_timestamps", new String[]{
         "................",
         ".############...",
         ".#..........#...",
         ".#.######...#...",
         ".#..........#...",
         ".#.####.....#...",
         ".#........####..",
         ".######..#..#.#.",
         ".....#..#..#..#.",
         ".....#.#...###.#",
         "......#........#",
         ".......#......#.",
         "........######..",
         "................",
         "................",
         "................"
      },
      "snaplook", new String[]{
         "................",
         ".....######.....",
         "....#......#....",
         "...#..#..#..#...",
         "...#........#...",
         "...#.#....#.#...",
         "...#..####..#...",
         "....#......#....",
         ".....######.....",
         "................",
         "..##........##..",
         ".#..........##..",
         "#.........######",
         ".#..........##..",
         "..##........##..",
         "................"
      },
      "auto_reconnect", new String[]{
         "................",
         ".....######.....",
         "...##......##...",
         "..#..........#..",
         ".#............#.",
         ".#.....#......#.",
         "#.....##.......#",
         "#....#####.....#",
         "#.....##.......#",
         ".#.....#......#.",
         ".#............#.",
         "..#.........###.",
         "...##......####.",
         ".....#######....",
         "................",
         "................"
      },
      "glass_mode", new String[]{
         "................",
         "...##########...",
         "..#..........#..",
         ".#.####.......#.",
         ".#.##.........#.",
         ".#.#..........#.",
         ".#............#.",
         ".#............#.",
         ".#............#.",
         ".#............#.",
         ".#..........#.#.",
         ".#.........##.#.",
         "..#..........#..",
         "...##########...",
         "................",
         "................"
      },
      "anchor_optimizer", new String[]{
         "................",
         "..############..",
         "..#..........#..",
         "..#.##....##.#..",
         "..#.#......#.#..",
         "..#....##....#..",
         "..#...####...#..",
         "..#...####...#..",
         "..#....##....#..",
         "..#.#......#.#..",
         "..#.##....##.#..",
         "..#..........#..",
         "..############..",
         "................",
         "................",
         "................"
      }
   );

   private static void drawPixels(GuiGraphicsExtractor g, String[] rows, int x, int y, int size) {
      int alpha = Math.round((float)ModMenuPrefs.iconOpacity() * 255.0F);
      int white = alpha << 24 | (tint == 0xFFFFFF ? 0xF2F2F5 : tint);
      int shadow = Math.round(alpha * (120.0F / 255.0F)) << 24;
      float cell = size / 16.0F;
      for (int pass = 0; pass < 2; pass++) {
         int off = pass == 0 ? 1 : 0;
         int color = pass == 0 ? shadow : white;
         for (int r = 0; r < rows.length; r++) {
            String row = rows[r];
            for (int c = 0; c < row.length(); c++) {
               if (row.charAt(c) != '#') {
                  continue;
               }
               int x0 = x + Math.round((c + off) * cell);
               int y0 = y + Math.round((r + off) * cell);
               int x1 = x + Math.round((c + off + 1) * cell);
               int y1 = y + Math.round((r + off + 1) * cell);
               if (x1 > x0 && y1 > y0) {
                  g.fill(x0, y0, x1, y1, color);
               }
            }
         }
      }
   }

   /** Media Player icon (not in the atlas): a rounded screen with a play triangle. */
   private static void drawPlay(GuiGraphicsExtractor g, int x, int y, int size) {
      int alpha = Math.round((float)ModMenuPrefs.iconOpacity() * 255.0F);
      int white = alpha << 24 | 0xFFFFFF;
      int dim = Math.round(alpha * 0.35F) << 24 | 0xFFFFFF;
      int pad = Math.max(1, size / 8);
      int w = size - pad * 2;
      int h = Math.round(w * 0.72F);
      int bx = x + pad;
      int by = y + (size - h) / 2;
      HudChrome.roundFill(g, bx, by, w, h, Math.max(2, size / 6), dim);
      // Right-pointing triangle, one row at a time.
      int th = Math.round(h * 0.5F);
      int ty = by + (h - th) / 2;
      int tx = bx + Math.round(w * 0.4F);
      for (int r = 0; r < th; r++) {
         int half = Math.min(r, th - 1 - r);
         int len = Math.max(1, Math.round(half * 1.15F));
         g.fill(tx, ty + r, tx + len, ty + r + 1, white);
      }
   }

   public static void drawLogo(GuiGraphicsExtractor g, int x, int y, int size) {
      BrandingRenderer.drawLogo(g, x, y, size);
   }

   private static int index(String id) {
      if (id == null) {
         return -1;
      }

      if ("custom_pause".equals(id)) {
         id = "settings";
      }

      for (int i = 0; i < ORDER.length; i++) {
         if (ORDER[i].equals(id)) {
            return i;
         }
      }

      return -1;
   }
}
