package com.xclientviewmodel;

import java.util.ArrayList;
import java.util.List;
import java.util.function.Consumer;
import java.util.function.Supplier;
import net.minecraft.ChatFormatting;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.AbstractSliderButton;
import net.minecraft.client.gui.components.AbstractWidget;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.components.Tooltip;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.Component;
import net.minecraft.util.Mth;

/**
 * Settings for the View Model mod. It doesn't pause or blur, so your hands stay visible
 * behind the panel and every change shows up live.
 */
public final class ViewModelScreen extends Screen {
    private static final String[] TABS = { "Transforms", "Swing Dynamics", "Consumables", "Misc" };
    private static final int ROW = 22;
    private static final int ACCENT = 0xFF55FF55;

    /** Remembered between openings so the menu comes back where you left it. */
    private static int tab;

    private final Screen parent;
    private final ViewModelConfig before = ViewModelConfig.settings().copy();
    private final List<Header> headers = new ArrayList<>();
    private int scroll;
    private int panelLeft, panelRight, panelTop, panelBottom, listTop, listBottom;

    private record Header(String text, int y, boolean section, int color) {}

    /**
     * One line of the list: a section header (control and custom both null), a labelled setting with a reset
     * button, or a custom line whose own widgets (already sized) sit right-aligned.
     */
    private record Row(String label, Supplier<AbstractWidget> control, Runnable reset,
            Supplier<List<AbstractWidget>> custom, int color) {
        Row(String label, Supplier<AbstractWidget> control, Runnable reset) {
            this(label, control, reset, null, 0xFFFFFFFF);
        }

        static Row header(String text) {
            return new Row(text, null, null);
        }

        static Row custom(String label, int color, Supplier<List<AbstractWidget>> widgets) {
            return new Row(label, null, null, widgets, color);
        }
    }

    // Profiles (Misc tab). The typed name is kept between openings like the tab.
    private static String nameDraft = "";
    private String pendingDelete = "";
    private String status = "";
    private int statusColor = ACCENT;
    private long statusUntil;

    public ViewModelScreen(Screen parent) {
        super(Component.literal("View Model"));
        this.parent = parent;
    }

    private static ViewModelConfig cfg() {
        return ViewModelConfig.settings();
    }

    @Override
    protected void init() {
        headers.clear();
        int panelW = Math.min(width - 24, 400);
        panelLeft = (width - panelW) / 2;
        panelRight = panelLeft + panelW;
        panelTop = 16;
        panelBottom = height - 12;

        int tabW = (panelW - 8) / TABS.length;
        for (int i = 0; i < TABS.length; i++) {
            final int index = i;
            Button b = Button.builder(Component.literal(TABS[i]), btn -> {
                tab = index;
                scroll = 0;
                rebuildWidgets();
            }).bounds(panelLeft + 4 + i * tabW, panelTop + 4, tabW - 2, 20).build();
            b.active = i != tab;
            addRenderableWidget(b);
        }

        listTop = panelTop + 42;
        listBottom = panelBottom - 30;
        List<Row> rows = rows();
        int maxScroll = Math.max(0, rows.size() * ROW - (listBottom - listTop));
        scroll = Mth.clamp(scroll, 0, maxScroll);

        int controlW = Math.min(150, panelW / 2 - 20);
        int resetX = panelRight - 26;
        int controlX = resetX - 4 - controlW;
        for (int i = 0; i < rows.size(); i++) {
            Row row = rows.get(i);
            int y = listTop + i * ROW - scroll;
            if (y < listTop || y + 20 > listBottom) continue;
            if (row.custom != null) {
                headers.add(new Header(row.label, y + 6, false, row.color));
                int x = panelRight - 6;
                List<AbstractWidget> ws = row.custom.get();
                for (int k = ws.size() - 1; k >= 0; k--) {
                    AbstractWidget w = ws.get(k);
                    x -= w.getWidth();
                    w.setX(x);
                    w.setY(y);
                    addRenderableWidget(w);
                    x -= 2;
                }
                continue;
            }
            if (row.control == null) {
                headers.add(new Header(row.label, y + 6, true, 0xFFE0E0E0));
                continue;
            }
            headers.add(new Header(row.label, y + 6, false, 0xFFFFFFFF));
            AbstractWidget control = row.control.get();
            control.setX(controlX);
            control.setY(y);
            control.setWidth(controlW);
            addRenderableWidget(control);
            addRenderableWidget(Button.builder(Component.literal("↺"), b -> {
                row.reset.run();
                rebuildWidgets();
            }).bounds(resetX, y, 20, 20).build());
        }

        int footW = Math.min(150, (panelW - 16) / 2);
        int cx = (panelLeft + panelRight) / 2;
        addRenderableWidget(Button.builder(Component.literal("Cancel"), b -> {
            ViewModelConfig.set(before);
            ViewModelConfig.save(); // loading a profile already wrote the file
            close();
        }).bounds(cx - footW - 4, panelBottom - 25, footW, 20).build());
        addRenderableWidget(Button.builder(Component.literal("Done"), b -> onClose())
                .bounds(cx + 4, panelBottom - 25, footW, 20).build());
    }

    private List<Row> rows() {
        List<Row> rows = new ArrayList<>();
        switch (tab) {
            case 0 -> {
                handRows(rows, "Main Hand", true);
                handRows(rows, "Off Hand", false);
            }
            case 1 -> {
                rows.add(Row.header("Swing Settings"));
                rows.add(new Row("Active Swing Mode", () -> cycle(), () -> cfg().swingMode = ViewModelConfig.SwingMode.DEFAULT));
                rows.add(new Row("Speed Modifier (Ticks)", () -> slider(-5, 10, 1, "%.0f",
                        () -> cfg().swingSpeed, v -> cfg().swingSpeed = Math.round(v)), () -> cfg().swingSpeed = 0));
                rows.add(Row.header("Progress Offsets"));
                rows.add(new Row("Main Hand Offset", () -> slider(0, 1, 0.01F, "%.2f",
                        () -> cfg().mainSwingOffset, v -> cfg().mainSwingOffset = v), () -> cfg().mainSwingOffset = 0));
                rows.add(new Row("Off Hand Offset", () -> slider(0, 1, 0.01F, "%.2f",
                        () -> cfg().offSwingOffset, v -> cfg().offSwingOffset = v), () -> cfg().offSwingOffset = 0));
                rows.add(Row.header("Swing Toggles"));
                rows.add(toggle("Disable Swing Animation", () -> cfg().disableSwing, v -> cfg().disableSwing = v));
            }
            case 2 -> {
                rows.add(Row.header("Animation Toggles"));
                rows.add(toggle("Enable Custom Animation", () -> cfg().customEatAnimation, v -> cfg().customEatAnimation = v));
                rows.add(toggle("Disable Vanilla Animation", () -> cfg().disableVanillaEat, v -> cfg().disableVanillaEat = v));
                rows.add(Row.header("Custom Intensity"));
                rows.add(new Row("Intensity X", () -> slider(0, 3, 0.05F, "%.2f",
                        () -> cfg().eatIntensityX, v -> cfg().eatIntensityX = v), () -> cfg().eatIntensityX = 1));
                rows.add(new Row("Intensity Y", () -> slider(0, 3, 0.05F, "%.2f",
                        () -> cfg().eatIntensityY, v -> cfg().eatIntensityY = v), () -> cfg().eatIntensityY = 1));
            }
            default -> {
                profileRows(rows);
                rows.add(Row.header("Extra Features"));
                rows.add(toggle("Old 1.8 Animations", () -> cfg().oldAnimations, v -> cfg().oldAnimations = v));
                rows.add(toggle("Idle Sword Slash Pose", () -> cfg().idleSwordPose, v -> cfg().idleSwordPose = v));
                rows.add(toggle("Disable Item Equip Animation", () -> cfg().disableEquipAnimation, v -> cfg().disableEquipAnimation = v));
                rows.add(toggle("Show Hands Holding Items", () -> cfg().showHands, v -> cfg().showHands = v));
                rows.add(toggle("Item Follows Hand", () -> cfg().itemFollowsHand, v -> cfg().itemFollowsHand = v));
                rows.add(toggle("Hide Hand Models Completely", () -> cfg().hideHands, v -> cfg().hideHands = v));
            }
        }
        return rows;
    }

    private void profileRows(List<Row> rows) {
        rows.add(Row.header("Profiles"));
        rows.add(Row.custom("Name", 0xFFFFFFFF, () -> {
            EditBox box = new EditBox(font, 0, 0, 120, 20, Component.literal("Profile name"));
            box.setMaxLength(ViewModelProfiles.MAX_NAME);
            box.setHint(Component.literal("Name your setup"));
            box.setValue(nameDraft);
            box.setResponder(v -> nameDraft = v);
            Button save = small("Save new", 58, () -> {
                String n = ViewModelProfiles.clean(nameDraft);
                if (n.isEmpty()) {
                    say("Type a name first", 0xFFFF5555);
                } else {
                    boolean had = ViewModelProfiles.exists(n);
                    ViewModelProfiles.saveCurrent(n);
                    nameDraft = "";
                    say(had ? "Updated " + n : "Saved " + n, ACCENT);
                }
            });
            return List.of(box, save);
        }));

        List<String> names = ViewModelProfiles.names();
        String active = ViewModelProfiles.active();
        if (names.isEmpty()) {
            rows.add(Row.custom("No profiles yet. Set up your hands, then save one", 0xFF8A8A94, List::of));
        }
        for (String name : names) {
            boolean on = name.equals(active);
            rows.add(Row.custom((on ? "> " : "") + name, on ? ACCENT : 0xFFFFFFFF, () -> {
                List<AbstractWidget> ws = new ArrayList<>();
                Button load = small("Load", 36, () -> {
                    ViewModelProfiles.load(name);
                    say("Loaded " + name, ACCENT);
                });
                load.active = !on;
                ws.add(tip(load, on ? "You're using this one" : "Use this profile"));
                ws.add(tip(small("Save", 34, () -> {
                    ViewModelProfiles.saveCurrent(name);
                    say("Saved your current hands to " + name, ACCENT);
                }), "Overwrite this profile with your current settings"));
                ws.add(tip(small("Rename", 44, () -> {
                    String n = ViewModelProfiles.clean(nameDraft);
                    if (n.isEmpty()) say("Type the new name in the Name box, then click Rename", 0xFFFFAA00);
                    else if (ViewModelProfiles.rename(name, n)) {
                        nameDraft = "";
                        say("Renamed to " + n, ACCENT);
                    } else say(n + " is already taken", 0xFFFF5555);
                }), "Rename to what's typed in the Name box"));
                ws.add(tip(small("↑", 16, () -> ViewModelProfiles.move(name, -1)), "Move up"));
                ws.add(tip(small("↓", 16, () -> ViewModelProfiles.move(name, 1)), "Move down"));
                ws.add(tip(small("Copy", 34, () -> {
                    minecraft.keyboardHandler.setClipboard(ViewModelProfiles.shareCode(name));
                    say("Code copied. Send it to a friend", ACCENT);
                }), "Copy a code to share this profile"));
                boolean confirm = name.equals(pendingDelete);
                Button del = Button.builder(confirm ? Component.literal("Sure?").withStyle(ChatFormatting.RED)
                        : Component.literal("X").withStyle(ChatFormatting.RED), b -> {
                    if (name.equals(pendingDelete)) {
                        ViewModelProfiles.delete(name);
                        pendingDelete = "";
                        say("Deleted " + name, 0xFFFF5555);
                    } else {
                        pendingDelete = name;
                    }
                    rebuildWidgets();
                }).size(confirm ? 36 : 18, 20).build();
                ws.add(tip(del, "Delete (click twice)"));
                return ws;
            }));
        }

        rows.add(Row.custom("Got a code from someone?", 0xFFB0B0BA, () -> List.of(tip(small("Paste code", 70, () -> {
            String added = ViewModelProfiles.importCode(minecraft.keyboardHandler.getClipboard());
            if (added == null) say("That's not a View Model code", 0xFFFF5555);
            else say("Added " + added + ". Click Load to use it", ACCENT);
        }), "Adds the profile code you copied"))));
        rows.add(Row.custom("Start over", 0xFFB0B0BA, () -> List.of(tip(small("Reset all", 70, () -> {
            ViewModelConfig.set(new ViewModelConfig());
            say("Everything is back to default (Cancel undoes it)", 0xFFFFAA00);
        }), "Put every View Model setting back to default"))));
    }

    /** A small button that runs the action, then redraws the list. */
    private Button small(String text, int w, Runnable action) {
        return Button.builder(Component.literal(text), b -> {
            pendingDelete = "";
            action.run();
            rebuildWidgets();
        }).size(w, 20).build();
    }

    private static Button tip(Button b, String text) {
        b.setTooltip(Tooltip.create(Component.literal(text)));
        return b;
    }

    private void say(String text, int color) {
        status = text;
        statusColor = color;
        statusUntil = System.currentTimeMillis() + 3000;
    }

    private void handRows(List<Row> rows, String title, boolean main) {
        Supplier<ViewModelConfig.Hand> h = () -> cfg().hand(main);
        rows.add(Row.header(title));
        rows.add(new Row("Scale", () -> slider(0.1F, 2, 0.01F, "%.2f", () -> h.get().scale, v -> h.get().scale = v),
                () -> h.get().scale = 1));
        rows.add(new Row("Position X", () -> slider(-1, 1, 0.01F, "%.2f", () -> h.get().x, v -> h.get().x = v), () -> h.get().x = 0));
        rows.add(new Row("Position Y", () -> slider(-1, 1, 0.01F, "%.2f", () -> h.get().y, v -> h.get().y = v), () -> h.get().y = 0));
        rows.add(new Row("Position Z", () -> slider(-1, 1, 0.01F, "%.2f", () -> h.get().z, v -> h.get().z = v), () -> h.get().z = 0));
        rows.add(new Row("Rotation X (Pitch)", () -> slider(-180, 180, 1, "%.0f°", () -> h.get().pitch, v -> h.get().pitch = v),
                () -> h.get().pitch = 0));
        rows.add(new Row("Rotation Y (Yaw)", () -> slider(-180, 180, 1, "%.0f°", () -> h.get().yaw, v -> h.get().yaw = v),
                () -> h.get().yaw = 0));
        rows.add(new Row("Rotation Z (Roll)", () -> slider(-180, 180, 1, "%.0f°", () -> h.get().roll, v -> h.get().roll = v),
                () -> h.get().roll = 0));
        // item-only settings belong to the item in this hand right now, and only ever move that item
        net.minecraft.world.item.ItemStack held = minecraft != null && minecraft.player != null
                ? (main ? minecraft.player.getMainHandItem() : minecraft.player.getOffhandItem())
                : net.minecraft.world.item.ItemStack.EMPTY;
        if (held.isEmpty()) {
            rows.add(Row.header(title + " Item Only"));
            rows.add(Row.custom("Hold an item in this hand to set it up", 0xFF8A8A94, List::of));
            return;
        }
        String id = ViewModelConfig.itemId(held);
        Supplier<ViewModelConfig.ItemAdjust> see = () -> h.get().peek(id);
        Supplier<ViewModelConfig.ItemAdjust> set = () -> h.get().edit(id);
        rows.add(Row.header(title + " Item Only: "
                + (id.equals(ViewModelConfig.SWORDS) ? "All Swords" : held.getHoverName().getString())));
        rows.add(new Row("Item Scale", () -> slider(0.1F, 3, 0.01F, "%.2f", () -> see.get().scale, v -> set.get().scale = v),
                () -> set.get().scale = 1));
        rows.add(new Row("Item Position X", () -> slider(-1, 1, 0.01F, "%.2f", () -> see.get().x, v -> set.get().x = v), () -> set.get().x = 0));
        rows.add(new Row("Item Position Y", () -> slider(-1, 1, 0.01F, "%.2f", () -> see.get().y, v -> set.get().y = v), () -> set.get().y = 0));
        rows.add(new Row("Item Position Z", () -> slider(-1, 1, 0.01F, "%.2f", () -> see.get().z, v -> set.get().z = v), () -> set.get().z = 0));
        rows.add(new Row("Item Rotation X", () -> slider(-180, 180, 1, "%.0f°", () -> see.get().pitch, v -> set.get().pitch = v),
                () -> set.get().pitch = 0));
        rows.add(new Row("Item Rotation Y", () -> slider(-180, 180, 1, "%.0f°", () -> see.get().yaw, v -> set.get().yaw = v),
                () -> set.get().yaw = 0));
        rows.add(new Row("Item Rotation Z", () -> slider(-180, 180, 1, "%.0f°", () -> see.get().roll, v -> set.get().roll = v),
                () -> set.get().roll = 0));
    }

    private static Row toggle(String label, Supplier<Boolean> get, Consumer<Boolean> set) {
        return new Row(label, () -> {
            Button[] self = new Button[1];
            self[0] = Button.builder(yesNo(get.get()), b -> {
                set.accept(!get.get());
                self[0].setMessage(yesNo(get.get()));
            }).size(20, 20).build();
            return self[0];
        }, () -> set.accept(false));
    }

    private static Component yesNo(boolean on) {
        return on ? Component.literal("Yes").withStyle(ChatFormatting.GREEN)
                : Component.literal("No").withStyle(ChatFormatting.RED);
    }

    private static Button cycle() {
        Button[] self = new Button[1];
        self[0] = Button.builder(Component.literal(cfg().swingMode.label), b -> {
            ViewModelConfig.SwingMode[] all = ViewModelConfig.SwingMode.values();
            cfg().swingMode = all[(cfg().swingMode.ordinal() + 1) % all.length];
            self[0].setMessage(Component.literal(cfg().swingMode.label));
        }).size(20, 20).build();
        return self[0];
    }

    private static AbstractWidget slider(float min, float max, float step, String format, Supplier<Number> get,
            Consumer<Float> set) {
        double start = (get.get().floatValue() - min) / (max - min);
        return new AbstractSliderButton(0, 0, 20, 20, Component.empty(), Mth.clamp(start, 0, 1)) {
            {
                updateMessage();
            }

            private float current() {
                float v = min + (float) value * (max - min);
                return Mth.clamp(Math.round(v / step) * step, min, max);
            }

            @Override
            protected void updateMessage() {
                setMessage(Component.literal(String.format(format, current())));
            }

            @Override
            protected void applyValue() {
                set.accept(current());
            }
        };
    }

    @Override
    public boolean mouseScrolled(double mouseX, double mouseY, double scrollX, double scrollY) {
        if (scrollY == 0) return false;
        scroll -= (int) Math.signum(scrollY) * ROW;
        rebuildWidgets();
        return true;
    }

    @Override
    public void extractBackground(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
        g.fill(panelLeft, panelTop, panelRight, panelBottom, 0xC8101014);
        g.outline(panelLeft, panelTop, panelRight - panelLeft, panelBottom - panelTop, 0xFF3A3A44);
    }

    @Override
    public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
        super.extractRenderState(g, mouseX, mouseY, partialTick);
        boolean showStatus = !status.isEmpty() && System.currentTimeMillis() < statusUntil;
        g.centeredText(font, showStatus ? status : "X Client View Model", (panelLeft + panelRight) / 2, panelTop + 29,
                showStatus ? statusColor : ACCENT);
        int mid = (panelLeft + panelRight) / 2;
        for (Header h : headers) {
            if (h.section) g.centeredText(font, h.text, mid, h.y, h.color);
            else g.text(font, h.text, panelLeft + 10, h.y, h.color, true);
        }
    }

    @Override
    public boolean isPauseScreen() {
        return false;
    }

    @Override
    public void onClose() {
        ViewModelConfig.save();
        close();
    }

    private void close() {
        minecraft.gui.setScreen(parent);
    }
}
