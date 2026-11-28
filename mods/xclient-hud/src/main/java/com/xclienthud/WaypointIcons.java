package com.xclienthud;

import net.minecraft.client.gui.GuiGraphicsExtractor;

/** Tiny 7x7 pixel icons for waypoints, drawn with fills so they scale with the marker. */
public final class WaypointIcons {
   public static final String[] IDS = new String[]{"dot", "home", "star", "flag", "heart", "sword", "pick", "chest", "skull", "portal"};
   public static final String[] NAMES = new String[]{"Dot", "Home", "Star", "Flag", "Heart", "Fight", "Mine", "Loot", "Skull", "Portal"};
   private static final String[][] GLYPHS = new String[][]{
      {"...#...", "..###..", ".#####.", "#######", ".#####.", "..###..", "...#..."},
      {"...#...", "..###..", ".#####.", "#######", ".#####.", ".##.##.", ".##.##."},
      {"...#...", "..###..", "#######", ".#####.", "..###..", ".##.##.", ".#...#."},
      {"#......", "#####..", "######.", "#####..", "#......", "#......", "#......"},
      {".......", ".##.##.", "#######", "#######", ".#####.", "..###..", "...#..."},
      {".....##", "....###", "...###.", "#.###..", ".###...", "..#....", ".#.#..."},
      {".####..", "#...##.", "....##.", "...#.#.", "..#....", ".#.....", "#......"},
      {".......", "#######", "#.....#", "###.###", "#.....#", "#######", "......."},
      {".#####.", "#######", "#..#..#", "#######", ".##.##.", "..###..", "......."},
      {"#######", "#.....#", "#.###.#", "#.#.#.#", "#.###.#", "#.....#", "#######"}
   };

   private WaypointIcons() {
   }

   public static String normalize(String icon, boolean death) {
      if (icon != null) {
         for (String id : IDS) {
            if (id.equals(icon)) {
               return id;
            }
         }
      }

      return death ? "skull" : "dot";
   }

   public static int index(String icon) {
      for (int i = 0; i < IDS.length; i++) {
         if (IDS[i].equals(icon)) {
            return i;
         }
      }

      return 0;
   }

   /** Draws the icon centered on (cx, cy) with each pixel {@code px} units wide. */
   public static void draw(GuiGraphicsExtractor g, String icon, int cx, int cy, int px, int color) {
      String[] rows = GLYPHS[index(icon)];
      int x0 = cx - 7 * px / 2;
      int y0 = cy - 7 * px / 2;

      for (int r = 0; r < 7; r++) {
         String row = rows[r];
         int c = 0;
         while (c < 7) {
            if (row.charAt(c) != '#') {
               c++;
               continue;
            }

            int start = c;
            while (c < 7 && row.charAt(c) == '#') {
               c++;
            }

            g.fill(x0 + start * px, y0 + r * px, x0 + c * px, y0 + (r + 1) * px, color);
         }
      }
   }
}
