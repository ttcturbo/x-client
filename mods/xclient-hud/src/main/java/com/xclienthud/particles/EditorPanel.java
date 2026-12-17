package com.xclienthud.particles;

import com.mojang.blaze3d.platform.InputConstants;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Random;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.resources.sounds.SimpleSoundInstance;
import net.minecraft.sounds.SoundEvents;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;

/**
 * The editor window: a grass-block title bar, categories down the left, a search box, and one row
 * per particle with a slider that goes Off - Less - Normal - More. Every change saves right away.
 */
public final class EditorPanel {
	private static final int PADDING = 6;
	private static final int HEADER_HEIGHT = 24;
	private static final int BAR_HEIGHT = 16;
	private static final int GROUP_HEIGHT = 22;
	private static final int ROW_HEIGHT = 22;
	private static final int SCROLLBAR_WIDTH = 6;
	private static final int CLOSE_SIZE = 11;
	private static final int BOTTOM_BUTTON_WIDTH = 70;
	private static final int WORD_WIDTH = 40;
	private static final int TRACK_HEIGHT = 8;
	private static final int KNOB_WIDTH = 8;
	private static final int KNOB_HEIGHT = 16;
	private static final int MAX_SEARCH_LENGTH = 40;
	/** Where the favorite star sits in each row, from the left of the list. */
	private static final int STAR_X = 5;
	/** Slider key for the "everything here" slider above the list. */
	private static final String GROUP_KEY = "#group";

	// Inventory-window colors.
	private static final int OUTLINE = 0xFF000000;
	private static final int PANEL = 0xFFC6C6C6;
	private static final int PANEL_LIGHT = 0xFFFFFFFF;
	private static final int PANEL_DARK = 0xFF555555;
	private static final int DARK_TEXT = 0xFF404040;
	private static final int LIST_BACK = 0xFF1C1C1C;
	private static final int ROW_EVEN = 0xFF262626;
	private static final int ROW_ODD = 0xFF202020;
	private static final int ROW_HOVER = 0xFF343434;
	private static final int WHITE = 0xFFFFFFFF;
	private static final int HOVER_TEXT = 0xFFFFFFA0;
	private static final int GREY_TEXT = 0xFFA0A0A0;
	private static final int DIM_TEXT = 0xFF707070;
	private static final int CHANGED_TEXT = 0xFFFFE070;
	private static final int GRASS = 0xFF5D9C3A;
	private static final int GRASS_DARK = 0xFF497F2C;
	private static final int DIRT = 0xFF7A563A;
	private static final int DIRT_DARK = 0xFF5E412B;
	private static final int DIRT_LIGHT = 0xFF8E6847;

	/** What a button is made of. Each kind looks like a different block. */
	private enum Style {
		STONE(0xFF7F7F7F, 0xFFA8A8A8, 0xFF4E4E4E),
		PLANKS(0xFF9C7F4E, 0xFFBC9862, 0xFF6B5428),
		EMERALD(0xFF2DB14D, 0xFF5FD97A, 0xFF117A2E),
		REDSTONE(0xFFB02E26, 0xFFDC4A3F, 0xFF6E1410);

		final int base;
		final int light;
		final int dark;

		Style(final int base, final int light, final int dark) {
			this.base = base;
			this.light = light;
			this.dark = dark;
		}
	}

	/** A little speck floating up through the title bar. */
	private static final class Sparkle {
		float px;
		float py;
		float speed;
		float life;
		int color;
	}

	private static final ParticleLevel[] LEVELS = ParticleLevel.values();

	private final Runnable onClose;
	private final Random random = new Random();
	private final List<Sparkle> sparkles = new ArrayList<>();
	private final List<ParticleCatalog.Category> categories = new ArrayList<>();
	/** Where each slider's knob is drawn right now (0 to 3), so it glides instead of jumping. */
	private final Map<String, Float> knobs = new HashMap<>();

	private ParticleCatalog.Category category = ParticleCatalog.Category.ALL;
	private String search = "";
	private List<ParticleCatalog.Entry> shown = List.of();
	private boolean shownDirty = true;

	private double scroll;
	private double drawnScroll;
	private boolean draggingScrollbar;
	private double dragStartMouseY;
	private double dragStartScroll;
	/** Slider being dragged (a particle id or {@link #GROUP_KEY}), or null. */
	private String draggingSlider;
	private long resetConfirmUntil;
	private long lastFrame;

	// Layout, worked out every frame in layout().
	private boolean laidOut;
	private int x;
	private int y;
	private int w;
	private int h;
	private int sideX;
	private int sideW;
	private int sideTop;
	private int sideBottom;
	private int categoryHeight;
	private int mainX;
	private int mainRight;
	private int searchY;
	private int groupY;
	private int listTop;
	private int listBottom;
	private int sliderX;
	private int sliderW;
	private int bottomY;

	public EditorPanel(final Runnable onClose) {
		this.onClose = onClose;
		for (ParticleCatalog.Category c : ParticleCatalog.Category.values()) {
			// "Other" and "Modded" only show up if something is in them; the lists you fill yourself always do.
			if (c == ParticleCatalog.Category.ALL || c == ParticleCatalog.Category.FAVORITES || c == ParticleCatalog.Category.CHANGED
				|| ParticleCatalog.count(c) > 0) {
				categories.add(c);
			}
		}
	}

	// ---------------------------------------------------------------- list

	private List<ParticleCatalog.Entry> shown() {
		if (shownDirty) {
			String needle = search.trim().toLowerCase(Locale.ROOT);
			List<ParticleCatalog.Entry> list = new ArrayList<>();
			for (ParticleCatalog.Entry entry : ParticleCatalog.entries()) {
				if (ParticleCatalog.inCategory(entry, category) &&(needle.isEmpty() || entry.searchText().contains(needle))) {
					list.add(entry);
				}
			}
			shown = list;
			shownDirty = false;
		}
		return shown;
	}

	private void select(final ParticleCatalog.Category c) {
		category = c;
		filterChanged();
	}

	private void filterChanged() {
		shownDirty = true;
		scroll = 0;
		drawnScroll = 0;
	}

	private int listInnerHeight() {
		return listBottom - listTop - 2;
	}

	private double maxScroll() {
		return Math.max(0, shown().size() * ROW_HEIGHT - listInnerHeight());
	}

	private void clampScroll() {
		scroll = Math.max(0, Math.min(scroll, maxScroll()));
	}

	// ---------------------------------------------------------------- layout

	private void layout(final int screenWidth, final int screenHeight) {
		w = Math.min(screenWidth - 12, 560);
		h = Math.min(screenHeight - 12, 360);
		x = (screenWidth - w) / 2;
		y = (screenHeight - h) / 2;

		sideW = w < 440 ? 100 : 122;
		sideX = x + PADDING;
		sideTop = y + HEADER_HEIGHT + 6;
		bottomY = y + h - PADDING - BAR_HEIGHT;
		sideBottom = bottomY - 5;
		categoryHeight = Math.max(11, Math.min(19, (sideBottom - sideTop) / categories.size()));

		mainX = sideX + sideW + PADDING;
		mainRight = x + w - PADDING;
		searchY = sideTop;
		groupY = searchY + BAR_HEIGHT + 4;
		listTop = groupY + GROUP_HEIGHT + 4;
		listBottom = sideBottom;

		int rowRight = mainRight - SCROLLBAR_WIDTH - 2;
		sliderW = Math.max(56, Math.min(130, (rowRight - mainX) * 2 / 5));
		sliderX = rowRight - WORD_WIDTH - sliderW - 4;
		laidOut = true;
	}

	/** X of the middle of notch 0 to 3 on a slider. */
	private int notchX(final double position) {
		return sliderX + KNOB_WIDTH / 2 + (int) Math.round(position * (sliderW - KNOB_WIDTH) / 3.0);
	}

	private ParticleLevel levelAt(final double mouseX) {
		double position = (mouseX - sliderX - KNOB_WIDTH / 2.0) / (sliderW - KNOB_WIDTH) * 3.0;
		return LEVELS[(int) Math.max(0, Math.min(3, Math.round(position)))];
	}

	// ---------------------------------------------------------------- drawing

	public void draw(final Gfx g, final int mouseX, final int mouseY, final int screenWidth, final int screenHeight) {
		Font font = Minecraft.getInstance().font;
		long now = System.nanoTime();
		float dt = lastFrame == 0 ? 0 : Math.min(0.1F, (now - lastFrame) / 1_000_000_000F);
		lastFrame = now;
		layout(screenWidth, screenHeight);
		clampScroll();
		drawnScroll += (scroll - drawnScroll) * Math.min(1, dt * 18);
		if (Math.abs(scroll - drawnScroll) < 0.5) {
			drawnScroll = scroll;
		}
		String hint = "Click or drag a bar:  Off  -  Less  -  Normal  -  More";

		drawWindow(g);
		drawHeader(g, font, mouseX, mouseY, dt);

		// Categories.
		for (int i = 0; i < categories.size(); i++) {
			ParticleCatalog.Category c = categories.get(i);
			int cy = sideTop + i * categoryHeight;
			boolean hovered = inside(mouseX, mouseY, sideX, cy, sideW, categoryHeight - 1);
			boolean selected = c == category;
			drawBox(g, sideX, cy, sideW, categoryHeight - 1, selected ? Style.PLANKS : Style.STONE, hovered, selected);
			int textX = sideX + 4;
			if (categoryHeight >= 18) {
				drawItem(g, c.icon(), sideX + 1, cy + (categoryHeight - 17) / 2);
				textX = sideX + 19;
			}
			String number = String.valueOf(ParticleCatalog.count(c));
			int numberX = sideX + sideW - 4 - font.width(number);
			int textY = cy + (categoryHeight - 1 - 8) / 2;
			g.text(fit(font, c.label, numberX - textX - 3), textX, textY, hovered ? HOVER_TEXT : WHITE, true);
			g.text(number, numberX, textY, c == ParticleCatalog.Category.CHANGED && !number.equals("0") ? CHANGED_TEXT : 0xFFDDDDDD, true);
		}

		// Search box, like vanilla's text fields. Typing anywhere goes into it.
		int searchW = mainRight - mainX;
		g.fill(mainX, searchY, mainX + searchW, searchY + BAR_HEIGHT, search.isEmpty() ? 0xFFA0A0A0 : WHITE);
		g.fill(mainX + 1, searchY + 1, mainX + searchW - 1, searchY + BAR_HEIGHT - 1, OUTLINE);
		boolean blink = (System.currentTimeMillis() / 500) % 2 == 0;
		if (search.isEmpty()) {
			g.text("Type to search...", mainX + 5, searchY + 4, DIM_TEXT, false);
		} else {
			String typed = fitLeft(font, search, searchW - 24);
			g.text(typed, mainX + 5, searchY + 4, 0xFFE0E0E0, true);
			if (blink) {
				g.text("_", mainX + 5 + font.width(typed), searchY + 4, 0xFFE0E0E0, true);
			}
			int clearX = mainRight - 12;
			boolean clearHovered = inside(mouseX, mouseY, clearX, searchY, 12, BAR_HEIGHT);
			g.text("x", clearX + 3, searchY + 4, clearHovered ? Style.REDSTONE.light : GREY_TEXT, false);
		}

		// One slider for everything listed, sitting on a plank shelf.
		List<ParticleCatalog.Entry> list = shown();
		drawBox(g, mainX, groupY, mainRight - mainX, GROUP_HEIGHT, Style.PLANKS, false, false);
		String groupName = !search.isBlank() ? "All " + list.size() + " results"
			: category == ParticleCatalog.Category.ALL ? "Every particle" : "All " + category.label;
		drawItem(g, category.icon(), mainX + 3, groupY + 3);
		g.text(fit(font, groupName, sliderX - mainX - 28), mainX + 22, groupY + 7, WHITE, true);
		ParticleLevel common = commonLevel(list);
		boolean groupHovered = !list.isEmpty() && inside(mouseX, mouseY, sliderX, groupY, sliderW, GROUP_HEIGHT);
		drawSlider(g, font, GROUP_KEY, groupY + GROUP_HEIGHT / 2, common, groupHovered, dt);
		if (groupHovered || GROUP_KEY.equals(draggingSlider)) {
			hint = "This bar changes every particle in the list below at once.";
		}

		// The list, sunk into the window like an inventory slot.
		g.fill(mainX, listTop, mainRight, listBottom, PANEL_DARK);
		g.fill(mainX + 1, listTop + 1, mainRight, listBottom, PANEL_LIGHT);
		g.fill(mainX + 1, listTop + 1, mainRight - 1, listBottom - 1, LIST_BACK);

		int innerTop = listTop + 1;
		int innerBottom = listBottom - 1;
		int rowRight = mainRight - 1 - SCROLLBAR_WIDTH;
		boolean mouseInList = inside(mouseX, mouseY, mainX + 1, innerTop, rowRight - mainX - 1, innerBottom - innerTop);
		g.clip(mainX + 1, innerTop, mainRight - 1, innerBottom);
		for (int i = (int) (drawnScroll / ROW_HEIGHT); i < list.size(); i++) {
			int ry = innerTop + i * ROW_HEIGHT - (int) drawnScroll;
			if (ry >= innerBottom) {
				break;
			}
			ParticleCatalog.Entry entry = list.get(i);
			ParticleLevel level = ParticleSettings.get(entry.id());
			boolean rowHovered = mouseInList && mouseY >= ry && mouseY < ry + ROW_HEIGHT && draggingSlider == null;
			g.fill(mainX + 1, ry, rowRight, ry + ROW_HEIGHT, rowHovered ? ROW_HOVER : i % 2 == 0 ? ROW_EVEN : ROW_ODD);
			if (level != ParticleLevel.NORMAL) {
				// A strip of the level's color on the left edge.
				g.fill(mainX + 1, ry, mainX + 3, ry + ROW_HEIGHT, level.color);
			}
			boolean favorite = ParticleSettings.isFavorite(entry.id());
			boolean starHovered = rowHovered && inside(mouseX, mouseY, mainX + STAR_X - 2, ry, 11, ROW_HEIGHT);
			drawStar(g, mainX + STAR_X, ry + 7, favorite ? (starHovered ? 0xFFFFF080 : 0xFFFFC820)
				: starHovered ? 0xFFB0A060 : rowHovered ? 0xFF606060 : 0xFF3C3C3C);
			drawItem(g, entry.icon(), mainX + 16, ry + 3);
			g.text(fit(font, entry.name(), sliderX - mainX - 40), mainX + 35, ry + 7,
				level == ParticleLevel.NORMAL ? WHITE : CHANGED_TEXT, true);

			boolean sliderHovered = rowHovered && mouseX >= sliderX - 2 && mouseX < sliderX + sliderW + 2;
			drawSlider(g, font, entry.id(), ry + ROW_HEIGHT / 2, level, sliderHovered, dt);
			if (rowHovered || entry.id().equals(draggingSlider)) {
				hint = starHovered ? (favorite ? "Click to take it out of Favorites." : "Click the star to add it to Favorites.")
					: sliderHovered ? levelAt(mouseX).help : level.help;
			}
		}
		if (list.isEmpty()) {
			String none = !search.isBlank() ? "No particles match \"" + search.trim() + "\"."
				: category == ParticleCatalog.Category.FAVORITES ? "Click the star on any particle to add it here."
				: "You haven't changed anything yet.";
			none = fit(font, none, mainRight - mainX - 12);
			g.text(none, (mainX + mainRight - font.width(none)) / 2, innerTop + 14, GREY_TEXT, false);
		}
		g.endClip();
		drawScrollbar(g, mouseX, mouseY);

		// Bottom bar: Reset All, a help line, and Done.
		boolean confirming = System.currentTimeMillis() < resetConfirmUntil;
		int resetX = x + PADDING;
		boolean resetHovered = inside(mouseX, mouseY, resetX, bottomY, BOTTOM_BUTTON_WIDTH, BAR_HEIGHT);
		drawBox(g, resetX, bottomY, BOTTOM_BUTTON_WIDTH, BAR_HEIGHT, Style.REDSTONE, resetHovered, false);
		drawCentered(g, font, confirming ? "Sure?" : "Reset All", resetX, bottomY, BOTTOM_BUTTON_WIDTH, BAR_HEIGHT,
			resetHovered ? HOVER_TEXT : WHITE);
		if (resetHovered) {
			hint = confirming ? "Click again to put every particle back to Normal." : "Puts every particle back to Normal.";
		}

		int doneX = x + w - PADDING - BOTTOM_BUTTON_WIDTH;
		boolean doneHovered = inside(mouseX, mouseY, doneX, bottomY, BOTTOM_BUTTON_WIDTH, BAR_HEIGHT);
		drawBox(g, doneX, bottomY, BOTTOM_BUTTON_WIDTH, BAR_HEIGHT, Style.EMERALD, doneHovered, false);
		drawCentered(g, font, "Done", doneX, bottomY, BOTTOM_BUTTON_WIDTH, BAR_HEIGHT, doneHovered ? HOVER_TEXT : WHITE);

		int hintLeft = resetX + BOTTOM_BUTTON_WIDTH + 6;
		String hintText = fit(font, hint, doneX - 6 - hintLeft);
		g.text(hintText, (hintLeft + doneX - 6 - font.width(hintText)) / 2, bottomY + 4, DARK_TEXT, false);
	}

	private void drawWindow(final Gfx g) {
		int x2 = x + w;
		int y2 = y + h;
		// Black outline with the corners cut off, like vanilla inventory windows.
		g.fill(x + 1, y, x2 - 1, y2, OUTLINE);
		g.fill(x, y + 1, x2, y2 - 1, OUTLINE);
		g.fill(x + 1, y + 1, x2 - 1, y2 - 1, PANEL);
		// White top-left edge, dark bottom-right edge.
		g.fill(x + 1, y + 1, x2 - 3, y + 3, PANEL_LIGHT);
		g.fill(x + 1, y + 1, x + 3, y2 - 3, PANEL_LIGHT);
		g.fill(x + 3, y2 - 3, x2 - 1, y2 - 1, PANEL_DARK);
		g.fill(x2 - 3, y + 3, x2 - 1, y2 - 1, PANEL_DARK);
	}

	/** The title bar: a strip of grass block with sparkles drifting up out of it. */
	private void drawHeader(final Gfx g, final Font font, final int mouseX, final int mouseY, final float dt) {
		int left = x + 1;
		int right = x + w - 1;
		int top = y + 1;
		int bottom = y + HEADER_HEIGHT;
		g.fill(left, top, right, bottom, DIRT);
		// Dirt speckles. Seeded by position so they stay put.
		for (int px = left; px < right - 2; px += 4) {
			for (int py = top + 6; py < bottom - 2; py += 4) {
				int hash = (px * 73856093) ^ (py * 19349663);
				int pick = Math.floorMod(hash, 7);
				if (pick == 0) {
					g.fill(px, py, px + 2, py + 2, DIRT_DARK);
				} else if (pick == 1) {
					g.fill(px, py, px + 2, py + 2, DIRT_LIGHT);
				}
			}
		}
		// Grass on top, with bits hanging down over the dirt.
		g.fill(left, top, right, top + 4, GRASS);
		for (int px = left; px < right; px += 2) {
			int drip = Math.floorMod(px * 2654435761L, 5);
			if (drip > 1) {
				g.fill(px, top + 4, px + 2, top + 4 + (drip - 1) * 2, drip == 4 ? GRASS_DARK : GRASS);
			}
		}
		g.fill(left, bottom, right, bottom + 1, OUTLINE);

		updateSparkles(dt, left, right, top, bottom);
		for (Sparkle s : sparkles) {
			int size = s.life > 0.5F ? 2 : 1;
			g.fill((int) s.px, (int) s.py, (int) s.px + size, (int) s.py + size, s.color);
		}

		drawItem(g, ParticleCatalog.stackOf(Items.FIREWORK_ROCKET), x + 5, y + 5);
		g.text("Particle Editor", x + 24, y + 9, WHITE, true);

		int closeX = x + w - CLOSE_SIZE - 6;
		int closeY = y + 7;
		boolean closeHovered = inside(mouseX, mouseY, closeX, closeY, CLOSE_SIZE, CLOSE_SIZE);
		drawBox(g, closeX, closeY, CLOSE_SIZE, CLOSE_SIZE, closeHovered ? Style.REDSTONE : Style.STONE, closeHovered, false);
		g.text("x", closeX + 3, closeY + 1, WHITE, true);
	}

	private void updateSparkles(final float dt, final int left, final int right, final int top, final int bottom) {
		for (int i = sparkles.size() - 1; i >= 0; i--) {
			Sparkle s = sparkles.get(i);
			s.py -= s.speed * dt;
			s.life -= dt * 0.6F;
			if (s.life <= 0 || s.py < top + 1) {
				sparkles.remove(i);
			}
		}
		if (sparkles.size() < 30 && random.nextFloat() < dt * 14) {
			Sparkle s = new Sparkle();
			s.px = left + 120 + random.nextInt(Math.max(1, right - left - 150));
			s.py = bottom - 3;
			s.speed = 6 + random.nextFloat() * 10;
			s.life = 1;
			s.color = switch (random.nextInt(5)) {
				case 0 -> ParticleLevel.FULL.color;
				case 1 -> ParticleLevel.DECREASED.color;
				case 2 -> 0xFF7FD4FF;
				case 3 -> 0xFFFF7FD0;
				default -> WHITE;
			};
			sparkles.add(s);
		}
	}

	/**
	 * A slider with four notches: Off, Less, Normal, More. The bar fills up to the knob in the
	 * level's color, and the word for it sits on the right. {@code level} is null when the
	 * particles it covers are on different levels.
	 */
	private void drawSlider(final Gfx g, final Font font, final String key, final int centerY, final ParticleLevel level,
		final boolean hovered, final float dt) {
		float target = level == null ? 1.5F : level.ordinal();
		float position = knobs.getOrDefault(key, target);
		position += (target - position) * Math.min(1, dt * 16);
		if (Math.abs(target - position) < 0.01F) {
			position = target;
		}
		knobs.put(key, position);

		int trackTop = centerY - TRACK_HEIGHT / 2;
		int trackRight = sliderX + sliderW;
		// Sunk-in track.
		g.fill(sliderX, trackTop, trackRight, trackTop + TRACK_HEIGHT, 0xFF0A0A0A);
		g.fill(sliderX + 1, trackTop + 1, trackRight - 1, trackTop + TRACK_HEIGHT - 1, 0xFF3A3A3A);
		int knobCenter = notchX(position);
		if (level != null && level != ParticleLevel.NONE) {
			g.fill(sliderX + 1, trackTop + 1, knobCenter, trackTop + TRACK_HEIGHT - 1, level.color);
			g.fill(sliderX + 1, trackTop + 1, knobCenter, trackTop + 3, brighten(level.color));
		}
		for (int n = 0; n < 4; n++) {
			int nx = notchX(n);
			g.fill(nx, trackTop + 2, nx + 1, trackTop + TRACK_HEIGHT - 2, 0x80000000);
		}

		// The knob is a little stone button.
		int knobX = knobCenter - KNOB_WIDTH / 2;
		int knobY = centerY - KNOB_HEIGHT / 2;
		drawBox(g, knobX, knobY, KNOB_WIDTH, KNOB_HEIGHT, Style.STONE, hovered || key.equals(draggingSlider), false);

		String word = level == null ? "Mixed" : level.label;
		g.text(word, trackRight + 6, centerY - 4, level == null ? GREY_TEXT : level.color, true);
	}

	private void drawScrollbar(final Gfx g, final int mouseX, final int mouseY) {
		int trackX = mainRight - 1 - SCROLLBAR_WIDTH;
		int top = listTop + 1;
		int height = listInnerHeight();
		g.fill(trackX, top, trackX + SCROLLBAR_WIDTH, top + height, 0xFF000000);
		if (maxScroll() <= 0) {
			return;
		}
		int thumbH = thumbHeight();
		int thumbY = top + (int) ((height - thumbH) * (drawnScroll / maxScroll()));
		boolean hovered = draggingScrollbar || inside(mouseX, mouseY, trackX, top, SCROLLBAR_WIDTH, height);
		// Same grey bevel as vanilla's scrollbars.
		g.fill(trackX, thumbY, trackX + SCROLLBAR_WIDTH, thumbY + thumbH, hovered ? 0xFFA0A0A0 : 0xFF808080);
		g.fill(trackX, thumbY, trackX + SCROLLBAR_WIDTH - 1, thumbY + thumbH - 1, hovered ? 0xFFE0E0E0 : 0xFFC0C0C0);
	}

	private int thumbHeight() {
		int height = listInnerHeight();
		int total = shown().size() * ROW_HEIGHT;
		return Math.max(16, Math.min(height, height * height / Math.max(1, total)));
	}

	/** Each row of the 7x7 star: where it starts and how wide it is. */
	private static final int[][] STAR = {{3, 1}, {3, 1}, {0, 7}, {1, 5}, {2, 3}, {1, 2}, {1, 1}};

	private static void drawStar(final Gfx g, final int sx, final int sy, final int color) {
		for (int row = 0; row < STAR.length; row++) {
			int start = STAR[row][0];
			g.fill(sx + start, sy + row, sx + start + STAR[row][1], sy + row + 1, color);
		}
		// The right leg mirrors the left one.
		g.fill(sx + 4, sy + 5, sx + 6, sy + 6, color);
		g.fill(sx + 5, sy + 6, sx + 6, sy + 7, color);
	}

	private static void drawItem(final Gfx g, final ItemStack stack, final int ix, final int iy) {
		if (stack != null) {
			g.item(stack, ix, iy);
		}
	}

	/** A beveled block-style button. Pressed ones have the bevel flipped, so they look pushed in. */
	private static void drawBox(final Gfx g, final int bx, final int by, final int bw, final int bh, final Style style,
		final boolean hovered, final boolean pressed) {
		int base = hovered ? brighten(style.base) : style.base;
		int topLeft = pressed ? style.dark : style.light;
		int bottomRight = pressed ? style.light : style.dark;
		int x2 = bx + bw;
		int y2 = by + bh;

		g.fill(bx, by, x2, y2, OUTLINE);
		g.fill(bx + 1, by + 1, x2 - 1, y2 - 1, bottomRight);
		g.fill(bx + 1, by + 1, x2 - 2, y2 - 2, topLeft);
		g.fill(bx + 2, by + 2, x2 - 2, y2 - 2, base);
		if (hovered) {
			// White border on hover, like vanilla buttons.
			g.fill(bx, by, x2, by + 1, WHITE);
			g.fill(bx, y2 - 1, x2, y2, WHITE);
			g.fill(bx, by, bx + 1, y2, WHITE);
			g.fill(x2 - 1, by, x2, y2, WHITE);
		}
	}

	private static void drawCentered(final Gfx g, final Font font, final String text, final int bx, final int by,
		final int bw, final int bh, final int color) {
		g.text(text, bx + (bw - font.width(text) + 1) / 2, by + (bh - 8) / 2, color, true);
	}

	/** Cuts the end off with ".." until the text fits. */
	private static String fit(final Font font, final String text, final int maxWidth) {
		if (font.width(text) <= maxWidth) {
			return text;
		}
		String cut = text;
		while (!cut.isEmpty() && font.width(cut + "..") > maxWidth) {
			cut = cut.substring(0, cut.length() - 1);
		}
		return cut + "..";
	}

	/** Cuts the start off instead, so you always see the end of what you're typing. */
	private static String fitLeft(final Font font, final String text, final int maxWidth) {
		String cut = text;
		while (!cut.isEmpty() && font.width(cut) > maxWidth) {
			cut = cut.substring(1);
		}
		return cut;
	}

	private static int brighten(final int color) {
		int r = Math.min(255, ((color >> 16) & 0xFF) + 28);
		int gr = Math.min(255, ((color >> 8) & 0xFF) + 28);
		int b = Math.min(255, (color & 0xFF) + 28);
		return (color & 0xFF000000) | (r << 16) | (gr << 8) | b;
	}

	/** The level every listed particle is on, or null if they differ. */
	private static ParticleLevel commonLevel(final List<ParticleCatalog.Entry> list) {
		ParticleLevel common = null;
		for (ParticleCatalog.Entry entry : list) {
			ParticleLevel level = ParticleSettings.get(entry.id());
			if (common == null) {
				common = level;
			} else if (common != level) {
				return null;
			}
		}
		return common == null ? ParticleLevel.NORMAL : common;
	}

	// ---------------------------------------------------------------- mouse

	/** Handles a mouse press. Returns true if it landed on the window. */
	public boolean mouseClicked(final double mouseX, final double mouseY, final int button) {
		if (!laidOut || !inside(mouseX, mouseY, x, y, w, h)) {
			return false;
		}
		if (button != InputConstants.MOUSE_BUTTON_LEFT) {
			return true;
		}

		if (inside(mouseX, mouseY, x + w - CLOSE_SIZE - 6, y + 7, CLOSE_SIZE, CLOSE_SIZE)
			|| inside(mouseX, mouseY, x + w - PADDING - BOTTOM_BUTTON_WIDTH, bottomY, BOTTOM_BUTTON_WIDTH, BAR_HEIGHT)) {
			playClick(1.0F);
			onClose.run();
			return true;
		}

		if (inside(mouseX, mouseY, x + PADDING, bottomY, BOTTOM_BUTTON_WIDTH, BAR_HEIGHT)) {
			long now = System.currentTimeMillis();
			if (now < resetConfirmUntil) {
				ParticleSettings.resetAll();
				resetConfirmUntil = 0;
				shownDirty = true;
				playClick(0.7F);
			} else {
				resetConfirmUntil = now + 3000;
				playClick(1.0F);
			}
			return true;
		}

		for (int i = 0; i < categories.size(); i++) {
			if (inside(mouseX, mouseY, sideX, sideTop + i * categoryHeight, sideW, categoryHeight - 1)) {
				playClick(1.0F);
				select(categories.get(i));
				return true;
			}
		}

		if (!search.isEmpty() && inside(mouseX, mouseY, mainRight - 12, searchY, 12, BAR_HEIGHT)) {
			playClick(1.0F);
			search = "";
			filterChanged();
			return true;
		}

		List<ParticleCatalog.Entry> list = shown();
		if (!list.isEmpty() && inside(mouseX, mouseY, sliderX - 4, groupY, sliderW + 8, GROUP_HEIGHT)) {
			draggingSlider = GROUP_KEY;
			slideTo(mouseX);
			return true;
		}

		int trackX = mainRight - 1 - SCROLLBAR_WIDTH;
		if (inside(mouseX, mouseY, trackX, listTop + 1, SCROLLBAR_WIDTH, listInnerHeight()) && maxScroll() > 0) {
			// Clicking the track jumps there, then you can keep dragging.
			int thumbH = thumbHeight();
			double fraction = (mouseY - listTop - 1 - thumbH / 2.0) / (listInnerHeight() - thumbH);
			scroll = Math.max(0, Math.min(1, fraction)) * maxScroll();
			drawnScroll = scroll;
			draggingScrollbar = true;
			dragStartMouseY = mouseY;
			dragStartScroll = scroll;
			return true;
		}

		if (inside(mouseX, mouseY, mainX + 1, listTop + 1, trackX - mainX - 1, listInnerHeight())) {
			int row = (int) ((mouseY - listTop - 1 + drawnScroll) / ROW_HEIGHT);
			if (row >= 0 && row < list.size()) {
				String id = list.get(row).id();
				if (mouseX >= mainX + STAR_X - 2 && mouseX < mainX + STAR_X + 9) {
					// Unstarring inside Favorites leaves the row there until you switch away, so you can undo it.
					ParticleSettings.toggleFavorite(id);
					playClick(ParticleSettings.isFavorite(id) ? 1.3F : 0.8F);
				} else if (mouseX >= sliderX - 4 && mouseX < sliderX + sliderW + 4) {
					draggingSlider = id;
					slideTo(mouseX);
				}
			}
		}
		return true;
	}

	/** Sets the slider being dragged to the notch nearest the mouse, clicking if it changed. */
	private void slideTo(final double mouseX) {
		ParticleLevel level = levelAt(mouseX);
		if (GROUP_KEY.equals(draggingSlider)) {
			List<ParticleCatalog.Entry> list = shown();
			if (commonLevel(list) != level) {
				ParticleSettings.setAll(list.stream().map(ParticleCatalog.Entry::id).toList(), level);
				playClick(level.clickPitch);
			}
		} else if (draggingSlider != null && ParticleSettings.get(draggingSlider) != level) {
			ParticleSettings.set(draggingSlider, level);
			playClick(level.clickPitch);
		}
	}

	/** Moves the scrollbar or a slider while it is being dragged. Returns true if it used the movement. */
	public boolean mouseDragged(final double mouseX, final double mouseY) {
		if (draggingSlider != null) {
			slideTo(mouseX);
			return true;
		}
		if (!draggingScrollbar) {
			return false;
		}
		double track = listInnerHeight() - thumbHeight();
		if (track > 0) {
			scroll = dragStartScroll + (mouseY - dragStartMouseY) / track * maxScroll();
			clampScroll();
			drawnScroll = scroll;
		}
		return true;
	}

	public boolean mouseReleased() {
		boolean was = draggingScrollbar || draggingSlider != null;
		draggingScrollbar = false;
		if (draggingSlider != null && category == ParticleCatalog.Category.CHANGED) {
			// Something set back to Normal drops out of "Changed", but only once you let go.
			shownDirty = true;
		}
		draggingSlider = null;
		return was;
	}

	public boolean mouseScrolled(final double mouseX, final double mouseY, final double amount) {
		if (!laidOut || !inside(mouseX, mouseY, x, y, w, h)) {
			return false;
		}
		if (inside(mouseX, mouseY, sideX, sideTop, sideW, sideBottom - sideTop)) {
			// Scrolling over the categories flips through them.
			int index = categories.indexOf(category) + (amount < 0 ? 1 : -1);
			if (index >= 0 && index < categories.size()) {
				select(categories.get(index));
				playClick(1.0F);
			}
			return true;
		}
		scroll -= amount * ROW_HEIGHT * 2;
		clampScroll();
		return true;
	}

	// ---------------------------------------------------------------- keyboard

	/** Backspace edits the search; arrows and Page Up/Down scroll. Esc falls through and closes. */
	public boolean keyPressed(final int key) {
		switch (key) {
			case InputConstants.KEY_BACKSPACE -> {
				if (!search.isEmpty()) {
					search = search.substring(0, search.length() - 1);
					filterChanged();
				}
				return true;
			}
			case InputConstants.KEY_DELETE -> {
				search = "";
				filterChanged();
				return true;
			}
			case InputConstants.KEY_UP -> scroll -= ROW_HEIGHT;
			case InputConstants.KEY_DOWN -> scroll += ROW_HEIGHT;
			case InputConstants.KEY_PAGEUP -> scroll -= listInnerHeight();
			case InputConstants.KEY_PAGEDOWN -> scroll += listInnerHeight();
			case InputConstants.KEY_HOME -> scroll = 0;
			case InputConstants.KEY_END -> scroll = maxScroll();
			default -> {
				return false;
			}
		}
		clampScroll();
		return true;
	}

	/** Anything you type goes into the search box. */
	public boolean charTyped(final int codepoint) {
		if (codepoint < 32 || codepoint == 127 || search.length() >= MAX_SEARCH_LENGTH) {
			return false;
		}
		search += new String(Character.toChars(codepoint));
		filterChanged();
		return true;
	}

	// ---------------------------------------------------------------- helpers

	private static boolean inside(final double px, final double py, final int left, final int top, final int bw, final int bh) {
		return px >= left && px < left + bw && py >= top && py < top + bh;
	}

	private static void playClick(final float pitch) {
		Minecraft.getInstance().getSoundManager().play(SimpleSoundInstance.forUI(SoundEvents.UI_BUTTON_CLICK, pitch));
	}
}
