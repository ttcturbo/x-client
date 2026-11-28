package com.xclienthud;

public enum HudPanel {
   FPS("fps", "fpsX", "fpsY", false),
   ARMOR("armor", "armorX", "armorY", false),
   KEYSTROKES("keystrokes", "keystrokesX", "keystrokesY", false),
   COMPASS("compass", "compassX", "compassY", false),
   COORDS("coords", "coordsX", "coordsY", true),
   PING("ping", "pingX", "pingY", true),
   POTIONS("potions", "potionsX", "potionsY", true),
   DIRECTION("direction", "directionX", "directionY", true),
   CLOCK("clock", "clockX", "clockY", true),
   SESSION("session", "sessionX", "sessionY", true),
   MEMORY("memory", "memoryX", "memoryY", true),
   REACH("reach", "reachX", "reachY", true),
   COMBO("combo", "comboX", "comboY", true),
   SPEED("speed", "speedX", "speedY", true),
   SERVER("server", "serverX", "serverY", true),
   DAY("day", "dayX", "dayY", true),
   BIOME("biome", "biomeX", "biomeY", true),
   CPS("cps", "cpsX", "cpsY", true),
   POT_COUNTER("pot_counter", "pot_counterX", "pot_counterY", true),
   INVENTORY("inventory", "inventoryX", "inventoryY", true),
   ITEMS("items", "itemsX", "itemsY", true),
   COOLDOWNS("cooldowns", "cooldownsX", "cooldownsY", true),
   TARGET("target", "targetX", "targetY", true),
   TOTEM_POPS("totem_pops", "totem_popsX", "totem_popsY", true),
   PEARL_TIMER("pearl_timer", "pearl_timerX", "pearl_timerY", true),
   PACK("pack", "packX", "packY", true),
   FOOD("food", "foodX", "foodY", true);

   /** Default stacks: a 37-tall panel plus a 3-unit gap, so neighbours never touch. */
   private static final int STACK_TOP = 16;
   private static final int STACK_STEP = 40;

   public final String id;
   public final String xKey;
   public final String yKey;
   public final boolean tip;

   HudPanel(String id, String xKey, String yKey, boolean tip) {
      this.id = id;
      this.xKey = xKey;
      this.yKey = yKey;
      this.tip = tip;
   }

   public static HudPanel byId(String id) {
      if (id == null) {
         return null;
      }

      for (HudPanel p : values()) {
         if (p.id.equals(id)) {
            return p;
         }
      }

      return null;
   }

   public boolean enabled() {
      return ModMenuPrefs.on(this.id);
   }

   public int storedX() {
      return ModMenuPrefs.intPref(this.xKey, -1);
   }

   public int storedY() {
      return ModMenuPrefs.intPref(this.yKey, -1);
   }

   public int defaultX(int guiW, int panelW) {
      return switch (this) {
         case FPS, KEYSTROKES, COORDS, PING, REACH, COMBO, SPEED, CPS, POT_COUNTER -> 16;
         case INVENTORY -> Math.max(8, (guiW - panelW) / 2);
         case ARMOR -> Math.max(8, guiW / 2 + 91 + 8);
         case COMPASS -> Math.max(8, (guiW - panelW) / 2);
         case POTIONS, DIRECTION, CLOCK, SESSION, MEMORY, SERVER, DAY, BIOME, TOTEM_POPS, PACK -> Math.max(8, guiW - panelW - 8);
         case ITEMS -> 16;
         case COOLDOWNS, PEARL_TIMER -> Math.max(8, (guiW - panelW) / 2);
         case TARGET -> Math.max(8, guiW / 2 + 24);
         case FOOD -> Math.max(8, guiW / 2 - 91 - 8 - panelW);
      };
   }

   public int defaultY(int guiH, int panelH) {
      return switch (this) {
         case FPS, CLOCK -> STACK_TOP;
         case ARMOR -> Math.max(8, guiH - panelH - 22);
         case KEYSTROKES -> Math.max(8, guiH - panelH - 8);
         case COMPASS -> 8;
         case REACH, SESSION -> STACK_TOP + STACK_STEP;
         case COMBO, DIRECTION -> STACK_TOP + STACK_STEP * 2;
         case SPEED, MEMORY -> STACK_TOP + STACK_STEP * 3;
         case SERVER, COORDS -> STACK_TOP + STACK_STEP * 4;
         case DAY, PING -> STACK_TOP + STACK_STEP * 5;
         case POTIONS -> STACK_TOP + STACK_STEP * 6;
         case ITEMS -> STACK_TOP + STACK_STEP * 6;
         case TOTEM_POPS -> STACK_TOP + STACK_STEP * 7;
         case BIOME -> Math.max(8, guiH / 2 + 2);
         case CPS -> Math.max(8, guiH / 2 - panelH - 2);
         case POT_COUNTER -> Math.max(8, guiH / 2 + 2);
         case INVENTORY -> 28;
         case PACK -> Math.max(8, guiH - panelH - 8);
         case COOLDOWNS -> Math.max(8, guiH - panelH - 64);
         case TARGET -> Math.max(8, guiH / 2 - panelH / 2);
         case PEARL_TIMER -> Math.max(8, guiH / 2 + 24);
         case FOOD -> Math.max(8, guiH - panelH - 8);
      };
   }

   public int resolveX(int guiW, int panelW) {
      return ModMenuPrefs.resolveX(this.storedX(), guiW, panelW, this.defaultX(guiW, panelW));
   }

   public int resolveY(int guiH, int panelH) {
      int fallback = Math.min(this.defaultY(guiH, panelH), Math.max(0, guiH - panelH));
      return ModMenuPrefs.resolveY(this.storedY(), guiH, panelH, fallback);
   }

   public float scale() {
      return ModMenuPrefs.panelScale(this.id);
   }

   public float bgOpacity() {
      float v = ModMenuPrefs.panelBgOpacity(this.id, this.defaultBgOpacity());
      // Glass Mode is a background style, so it shows even on HUDs whose background was turned down.
      return HudChrome.glass() ? Math.max(v, 0.7F) : v;
   }

   private float defaultBgOpacity() {
      return switch (this) {
         case FPS -> 0.9F;
         case ARMOR -> 0.35F;
         case KEYSTROKES -> 0.62F;
         case COMPASS -> 0.45F;
         default -> 0.72F;
      };
   }
}
