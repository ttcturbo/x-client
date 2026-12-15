package com.xclientviewmodel;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import java.nio.file.Files;
import java.nio.file.Path;
import net.fabricmc.loader.api.FabricLoader;

/** Every View Model setting (Right Shift menu → View Model). Field names are the JSON keys in config/xclient-viewmodel.json. */
public final class ViewModelConfig {
    public enum SwingMode {
        DEFAULT("Default"), SMOOTH("Smooth"), STAB("Stab"), CHOP("Chop"), SPIN("Spin"), SLIDE("Slide");

        public final String label;

        SwingMode(String label) {
            this.label = label;
        }
    }

    /** One hand's transform. Rotations are degrees; X position and yaw/roll mirror for the left arm. */
    public static final class Hand {
        public float scale = 1.0F;
        public float x, y, z;
        public float pitch, yaw, roll;
        /**
         * Item-only settings, one set per item (keyed by item id like "minecraft:diamond_sword"). They move just that
         * item: the fist stays where it is, and every other item is left alone.
         */
        public java.util.Map<String, ItemAdjust> items = new java.util.LinkedHashMap<>();

        boolean isDefault() {
            return scale == 1.0F && x == 0 && y == 0 && z == 0 && pitch == 0 && yaw == 0 && roll == 0 && items.isEmpty();
        }

        /** This item's settings, or null when it has none. */
        public ItemAdjust item(net.minecraft.world.item.ItemStack stack) {
            if (items == null || stack == null || stack.isEmpty()) return null;
            ItemAdjust a = items.get(itemId(stack));
            return a == null || a.isDefault() ? null : a;
        }

        /** This item's settings for the settings screen, made when first changed. */
        public ItemAdjust edit(String id) {
            if (items == null) items = new java.util.LinkedHashMap<>();
            return items.computeIfAbsent(id, k -> new ItemAdjust());
        }

        /** Shown values for an item with nothing set yet. */
        public ItemAdjust peek(String id) {
            ItemAdjust a = items == null ? null : items.get(id);
            return a != null ? a : ItemAdjust.NONE;
        }

        void prune() {
            if (items == null) items = new java.util.LinkedHashMap<>();
            items.values().removeIf(a -> a == null || a.isDefault());
        }
    }

    /** One item's own move, turn and size, about the fist. */
    public static final class ItemAdjust {
        static final ItemAdjust NONE = new ItemAdjust();

        public float scale = 1.0F;
        public float x, y, z;
        public float pitch, yaw, roll;

        public boolean isDefault() {
            return scale == 1.0F && x == 0 && y == 0 && z == 0 && pitch == 0 && yaw == 0 && roll == 0;
        }
    }

    public static String itemId(net.minecraft.world.item.ItemStack stack) {
        return String.valueOf(net.minecraft.core.registries.BuiltInRegistries.ITEM.getKey(stack.getItem()));
    }

    public Hand mainHand = new Hand();
    public Hand offHand = new Hand();

    public SwingMode swingMode = SwingMode.DEFAULT;
    /** Added to the swing length in ticks (vanilla is 6). Negative is faster. */
    public int swingSpeed = 0;
    /** Pushes the resting pose part of the way into a swing, 0..1. */
    public float mainSwingOffset = 0, offSwingOffset = 0;
    public boolean disableSwing = false;

    public boolean customEatAnimation = false;
    public boolean disableVanillaEat = false;
    public float eatIntensityX = 1.0F, eatIntensityY = 1.0F;

    public boolean oldAnimations = false;
    public boolean idleSwordPose = false;
    public boolean disableEquipAnimation = false;
    public boolean hideHands = false;
    /** Draw your arm holding whatever is in each hand, not just when the hand is empty. */
    public boolean showHands = false;
    /**
     * The held item turns with the hand. Off: items vanilla holds at their own angle (shield, crossbow, trident, and
     * GreyLine's held items) keep that angle while the arm turns.
     */
    public boolean itemFollowsHand = true;

    private static final Gson GSON = new GsonBuilder().setPrettyPrinting().create();
    private static ViewModelConfig current = new ViewModelConfig();

    private static final ViewModelConfig OFF = new ViewModelConfig();

    /**
     * What the hands use. While the View Model module is off in the Right Shift menu this is the vanilla
     * defaults, so nothing changes until the player turns it on. (GreyLine also reads this by reflection.)
     */
    public static ViewModelConfig get() {
        return com.xclienthud.ModMenuPrefs.on("viewmodel") ? current : OFF;
    }

    /** The saved settings, for the settings screen, whether the module is on or not. */
    public static ViewModelConfig settings() {
        return current;
    }

    public static void set(ViewModelConfig cfg) {
        current = cfg;
    }

    public ViewModelConfig copy() {
        return GSON.fromJson(GSON.toJson(this), ViewModelConfig.class);
    }

    public Hand hand(boolean main) {
        return main ? mainHand : offHand;
    }

    private static Path file() {
        return FabricLoader.getInstance().getConfigDir().resolve("xclient-viewmodel.json");
    }

    public static void load() {
        try {
            Path f = file();
            if (!Files.exists(f)) return;
            ViewModelConfig cfg = GSON.fromJson(Files.readString(f), ViewModelConfig.class);
            if (cfg == null) return;
            if (cfg.mainHand == null) cfg.mainHand = new Hand();
            if (cfg.offHand == null) cfg.offHand = new Hand();
            if (cfg.swingMode == null) cfg.swingMode = SwingMode.DEFAULT;
            cfg.mainHand.prune();
            cfg.offHand.prune();
            current = cfg;
        } catch (Exception e) {
            XClientViewModel.LOG.warn("Could not read View Model settings, using defaults", e);
        }
    }

    public static void save() {
        try {
            Path f = file();
            Files.createDirectories(f.getParent());
            if (current.mainHand != null) current.mainHand.prune();
            if (current.offHand != null) current.offHand.prune();
            Files.writeString(f, GSON.toJson(current));
        } catch (Exception e) {
            XClientViewModel.LOG.warn("Could not save View Model settings", e);
        }
    }
}
