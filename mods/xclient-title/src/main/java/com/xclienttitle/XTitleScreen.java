package com.xclienttitle;

import com.mojang.blaze3d.platform.InputConstants;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.xclienttitle.mixin.GuiGraphicsAccessor;
import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.Path;
import com.mojang.authlib.GameProfile;
import java.util.function.Supplier;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.AbstractWidget;
import net.minecraft.client.gui.narration.NarrationElementOutput;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.multiplayer.JoinMultiplayerScreen;
import net.minecraft.client.gui.screens.worldselection.SelectWorldScreen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.client.model.geom.ModelLayers;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.Identifier;
import net.minecraft.util.Util;
import net.minecraft.world.entity.player.PlayerModelType;
import net.minecraft.world.entity.player.PlayerSkin;
import org.joml.Matrix3x2fStack;

/**
 * X Client main menu: vanilla panorama, X Client logo with its own splash, a text menu,
 * and your skin (with cape) walking in to wave. Drag the player to spin them.
 */
public class XTitleScreen extends Screen {
    /** Baked at build time from the launcher's X logo; white mask, tinted by the accent when drawn. */
    private static final Identifier X_MARK = Identifier.fromNamespaceAndPath("xclienttitle", "textures/gui/x_mark.png");

    // Intro timeline, seconds.
    private static final float WALK_S = 2.6f;
    private static final float TURN_S = 0.45f;
    private static final float WAVE_S = 2.2f;
    /** Longest we wait for the real skin to download before walking in anyway. */
    private static final long SKIN_WAIT_MS = 2500;
    /** After letting go of a spin, wait this long before easing back to face the camera. */
    private static final long SPIN_SETTLE_MS = 2500;

    private static boolean introPending = true;

    /** "Press Enter" gate: shown the first time the title screen opens after Minecraft starts. */
    private static boolean entered;
    /** Length of the gate's exit: the logo spins, then glides up into the menu. */
    private static final float ENTER_S = 1.25f;
    private static final float SPIN_S = 0.65f;
    private final boolean gate = !entered;
    private long enterAt = -1;

    /**
     * Your profile with its skin data. Minecraft looks this up once at startup; if Mojang's
     * session server times out then, it never retries and the title screen shows a default
     * skin. We keep retrying in the background until the textures arrive.
     */
    private static volatile GameProfile skinProfile;
    private static volatile boolean skinFetching;
    private static long nextSkinFetchAt;
    private static long skinFetchDelay = 2000;
    private GameProfile lookupProfile;

    private int menuIndex;
    private Supplier<PlayerSkin> skin;
    private WavingPlayerModel wideModel;
    private WavingPlayerModel slimModel;
    private CapeModel capeModel;
    private final long openedAt = Util.getMillis();
    private final boolean playIntro;
    private long introStart = -1;
    private float waveAgainAt = -1f;
    private int accent = 0xFFA855F7;
    private boolean rainbow;
    private long accentCheckedAt;
    private long accentFileTime = -1;

    // Drag-to-spin.
    private boolean dragging;
    private boolean dragMoved;
    private float spin;
    private long spinReleasedAt;
    private long lastFrame = Util.getMillis();

    // Character bounds from the last frame, for clicks and drags.
    private int charX0, charY0, charX1, charY1;

    public XTitleScreen() {
        super(Component.literal("X Client"));
        this.playIntro = introPending;
        introPending = false;
    }

    /** Next title screen walks the player in again (called after leaving a world). */
    public static void replayIntro() {
        introPending = true;
    }

    private float enterT() {
        return enterAt < 0 ? 0f : (Util.getMillis() - enterAt) / 1000f;
    }

    /** The gate is up, or still playing its exit animation. */
    private boolean gateBusy() {
        return gate && (enterAt < 0 || enterT() < ENTER_S);
    }

    private void enter() {
        if (!gate || enterAt >= 0) return;
        enterAt = Util.getMillis();
        entered = true;
    }

    /** When the menu entries start sliding in. */
    private long menuBase() {
        if (!gate) return openedAt;
        return enterAt < 0 ? Long.MAX_VALUE / 4 : enterAt + (long) (ENTER_S * 650);
    }

    @Override
    public boolean keyPressed(KeyEvent event) {
        if (gateBusy()) {
            int k = event.key();
            if (k == InputConstants.KEY_RETURN || k == InputConstants.KEY_NUMPADENTER || k == InputConstants.KEY_SPACE) enter();
            return true;
        }
        return super.keyPressed(event);
    }

    @Override
    protected void init() {
        accentCheckedAt = 0;
        refreshAccent();
        if (wideModel == null) {
            var models = minecraft.getEntityModels();
            wideModel = new WavingPlayerModel(models.bakeLayer(ModelLayers.PLAYER));
            slimModel = new WavingPlayerModel(models.bakeLayer(ModelLayers.PLAYER_SLIM));
            capeModel = new CapeModel(models.bakeLayer(ModelLayers.PLAYER_CAPE));
        }
        refreshSkinLookup();

        menuIndex = 0;
        int y = menuTop();
        int step = 20;
        add(y, "Singleplayer", () -> minecraft.gui.setScreen(new SelectWorldScreen(this)));
        y += step;
        add(y, "Multiplayer", () -> minecraft.gui.setScreen(new JoinMultiplayerScreen(this)));
        y += step;
        add(y, "Minecraft Settings", () -> openOptions());
        y += step;
        Method clientMenu = findClientMenu();
        if (clientMenu != null) {
            add(y, "Client", () -> {
                try {
                    clientMenu.invoke(null, minecraft);
                } catch (ReflectiveOperationException ignored) {
                    // HUD mod changed; nothing to open.
                }
            });
            y += step;
        }
        add(y, "Quit Game", minecraft::stop);
    }

    private int logoTop() {
        return Math.max(12, height / 8);
    }

    private int menuTop() {
        return logoTop() + logoMarkSize() + Math.max(28, height / 9);
    }

    private float wordScale() {
        return Math.max(1.5f, Math.min(2.5f, height / 120f));
    }

    /** Height of the X mark, sized to the "Client" wordmark beside it. */
    private int logoMarkSize() {
        return (int) (font.lineHeight * wordScale() * 1.25f);
    }

    private void add(int y, String label, Runnable action) {
        addRenderableWidget(new MenuText(width / 2, y, label, action, menuIndex++));
    }

    /** The X Client HUD mod's in-game menu, if installed. */
    private static Method findClientMenu() {
        try {
            Class<?> c = Class.forName("com.xclienthud.ModMenuController");
            return c.getMethod("open", Minecraft.class);
        } catch (ReflectiveOperationException | LinkageError e) {
            return null;
        }
    }

    /** Re-read the launcher's accent when appearance.json changes (checked about once a second). */
    private void refreshAccent() {
        long now = Util.getMillis();
        if (now - accentCheckedAt < 1000) return;
        accentCheckedAt = now;
        try {
            Path file = FabricLoader.getInstance().getGameDir().resolve("appearance.json");
            long modified = Files.isRegularFile(file) ? Files.getLastModifiedTime(file).toMillis() : 0L;
            if (modified != accentFileTime) {
                accentFileTime = modified;
                loadAccent();
            }
        } catch (Exception ignored) {
            // Keep the current colour.
        }
    }

    private void loadAccent() {
        try {
            Path file = FabricLoader.getInstance().getGameDir().resolve("appearance.json");
            if (!Files.isRegularFile(file)) return;
            JsonObject json = JsonParser.parseString(Files.readString(file)).getAsJsonObject();
            if (json.has("accentColor")) {
                String hex = json.get("accentColor").getAsString().replace("#", "");
                if (hex.length() == 6) accent = 0xFF000000 | Integer.parseInt(hex, 16);
            }
            rainbow = json.has("accentMode") && "rainbow".equals(json.get("accentMode").getAsString());
        } catch (Exception ignored) {
            // Keep the default purple.
        }
    }

    private int accentNow() {
        if (!rainbow) return accent;
        float hue = (Util.getMillis() % 6000L) / 6000f;
        return 0xFF000000 | hsv(hue, 0.65f, 1f);
    }

    @Override
    public boolean isPauseScreen() {
        return false;
    }

    @Override
    public boolean shouldCloseOnEsc() {
        return false;
    }

    // ---------------------------------------------------------------- input

    private boolean overCharacter(double mx, double my) {
        return mx >= charX0 && mx <= charX1 && my >= charY0 && my <= charY1;
    }

    @Override
    public boolean mouseClicked(MouseButtonEvent event, boolean doubleClick) {
        if (gateBusy()) {
            enter();
            return true;
        }
        if (event.button() == InputConstants.MOUSE_BUTTON_LEFT && overCharacter(event.x(), event.y()) && introTime() >= WALK_S) {
            dragging = true;
            dragMoved = false;
            return true;
        }
        return super.mouseClicked(event, doubleClick);
    }

    @Override
    public boolean mouseDragged(MouseButtonEvent event, double dx, double dy) {
        if (dragging) {
            spin += (float) dx * 2.5f;
            if (Math.abs(dx) > 0.5) dragMoved = true;
            return true;
        }
        return super.mouseDragged(event, dx, dy);
    }

    @Override
    public boolean mouseReleased(MouseButtonEvent event) {
        if (dragging) {
            dragging = false;
            spinReleasedAt = Util.getMillis();
            // A click without a drag says hi again.
            float t = introTime();
            if (!dragMoved && t > WALK_S + TURN_S + WAVE_S * 0.8f) waveAgainAt = t;
            return true;
        }
        return super.mouseReleased(event);
    }

    // ---------------------------------------------------------------- background

    @Override
    public void extractBackground(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
        extractPanorama(g, 1f);
        refreshAccent();

        float t = (Util.getMillis() - openedAt) / 1000f;
        int acc = accentNow();

        // Darken for readability, with an accent tint from the top.
        g.fillGradient(0, 0, width, height, 0x66000000, 0x99000000);
        g.fillGradient(0, 0, width, height / 2, withAlpha(acc, 0x22), 0x00000000);
        if (gateBusy()) g.fill(0, 0, width, height, withAlpha(0xFF000000, (int) (0xA0 * (1f - gateMove()))));

        // Drifting X marks.
        Matrix3x2fStack pose = g.pose();
        for (int i = 0; i < 18; i++) {
            float seed = i * 12.9898f;
            float rx = frac((float) Math.sin(seed) * 43758.545f);
            float ry = frac((float) Math.sin(seed * 1.7f) * 24634.634f);
            float speed = 4f + frac(rx * 7.1f) * 8f;
            float size = 3f + frac(ry * 5.3f) * 5f;
            // Keep them off the middle column where the logo and menu sit.
            float side = rx < 0.5f ? rx * 0.5f : 0.75f + (rx - 0.5f) * 0.5f;
            float px = width * side + (float) Math.sin(t * 0.5f + i) * 6f;
            float py = ((ry * (height + 40)) - t * speed) % (height + 40);
            if (py < 0) py += height + 40;
            py -= 20;
            float rot = t * (0.3f + rx * 0.5f) + i;
            int a = 0x58 + (int) (frac(rx * 3.3f) * 0x3C);
            pose.pushMatrix();
            pose.translate(px, py);
            pose.rotate(rot + (float) Math.PI / 4f);
            int s = (int) size;
            // One bar plus two half bars, so the middle isn't drawn twice and every part has the same opacity.
            int c = withAlpha(acc, a);
            g.fill(-s, -1, s, 1, c);
            g.fill(-1, -s, 1, -1, c);
            g.fill(-1, 1, 1, s, c);
            pose.popMatrix();
        }
    }

    // ---------------------------------------------------------------- foreground

    @Override
    public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
        super.extractRenderState(g, mouseX, mouseY, partialTick);
        float t = (Util.getMillis() - openedAt) / 1000f;
        float fade = clamp01(t / 0.6f);

        renderLogo(g, fade);
        renderCharacter(g);

        String version = FabricLoader.getInstance().getModContainer("minecraft")
            .map(m -> m.getMetadata().getVersion().getFriendlyString())
            .orElse("");
        int mods = FabricLoader.getInstance().getAllMods().size();
        g.text(font, "Minecraft " + version + " (" + mods + " Mods)", 2, height - 10, 0xFFFFFFFF, true);
        String brand = "X Client";
        g.text(font, brand, width - font.width(brand) - 2, height - 10, 0xFFFFFFFF, true);
    }

    /** "X Client" wordmark: the X is the X Client logo in the accent colour, with the yellow splash. */
    private void renderLogo(GuiGraphicsExtractor g, float fade) {
        int acc = accentNow();
        int alpha = (int) (255 * fade);
        float wordScale = wordScale();
        // Not bold: bold redraws each glyph offset, which leaves gaps/ghosting in the HUD's font.
        String client = "Client";
        int wordW = (int) (font.width(client) * wordScale);
        int wordH = (int) (font.lineHeight * wordScale);
        int mark = logoMarkSize();
        int gap = Math.max(3, mark / 6);
        int left = width / 2 - (mark + gap + wordW) / 2;
        int top = logoTop();

        // Logo X: a soft darker copy for depth, then the accent-tinted mark.
        int shadow = Math.max(1, mark / 16);
        Matrix3x2fStack pose = g.pose();
        if (gateBusy()) {
            renderGate(g, fade, acc, left, top, mark, left + mark + gap, top + (mark - wordH) / 2 + (int) wordScale);
            return;
        }
        g.blit(RenderPipelines.GUI_TEXTURED, X_MARK, left + shadow, top + shadow, 0f, 0f, mark, mark, mark, mark,
            withAlpha(darken(acc, 0.35f), alpha * 3 / 4));
        g.blit(RenderPipelines.GUI_TEXTURED, X_MARK, left, top, 0f, 0f, mark, mark, mark, mark, withAlpha(acc, alpha));

        int wordX = left + mark + gap;
        int wordY = top + (mark - wordH) / 2 + (int) wordScale;
        pose.pushMatrix();
        pose.translate(wordX, wordY);
        pose.scale(wordScale, wordScale);
        g.text(font, client, 0, 0, withAlpha(0xFFFFFFFF, alpha), true);
        pose.popMatrix();
    }

    /** Spin progress of the logo after Enter (0..1). */
    private float gateSpin() {
        return enterAt < 0 ? 0f : easeInOut(clamp01(enterT() / SPIN_S));
    }

    /** How far the logo has travelled from the gate's centre to its menu spot (0..1). */
    private float gateMove() {
        if (enterAt < 0) return 0f;
        float start = SPIN_S * 0.7f;
        return easeInOut(clamp01((enterT() - start) / (ENTER_S - start)));
    }

    /** X mark centred on (cx, cy), size px wide, rotated by rot radians. */
    private void drawMark(GuiGraphicsExtractor g, float cx, float cy, float size, float rot, int color) {
        Matrix3x2fStack pose = g.pose();
        pose.pushMatrix();
        pose.translate(cx, cy);
        pose.rotate(rot);
        pose.scale(size / 128f, size / 128f);
        g.blit(RenderPipelines.GUI_TEXTURED, X_MARK, -64, -64, 0f, 0f, 128, 128, 128, 128, color);
        pose.popMatrix();
    }

    /**
     * "Press Enter" gate: a big glowing X with the name under it. After Enter the text fades,
     * the X spins once and then glides up and shrinks into the menu's logo spot.
     */
    private void renderGate(GuiGraphicsExtractor g, float fade, int acc, int left, int top, int mark, int wordX, int wordY) {
        float et = enterT();
        float spinP = gateSpin();
        float move = gateMove();
        float now = (Util.getMillis() - openedAt) / 1000f;
        int alpha = (int) (255 * fade);

        float big = Math.min(height * 0.3f, width * 0.22f);
        float gx = width / 2f;
        float gy = height * 0.4f + (float) Math.sin(now * 1.4f) * 3.5f * (1f - move);
        float cx = gx + (left + mark / 2f - gx) * move;
        float cy = gy + (top + mark / 2f - gy) * move;
        float size = (big + (mark - big) * move) * (1f + 0.14f * (float) Math.sin(spinP * Math.PI));
        float rot = spinP * (float) (Math.PI * 2);

        // Soft glow that breathes while waiting, gone by the time the logo lands.
        float breathe = 0.75f + 0.25f * (float) Math.sin(now * 2.2f);
        for (int i = 3; i >= 1; i--) {
            int a = (int) (alpha * 0.09f * breathe * (1f - move));
            drawMark(g, cx, cy, size * (1f + 0.07f * i), rot, withAlpha(acc, a));
        }
        float shadow = Math.max(1f, size / 16f);
        drawMark(g, cx + shadow, cy + shadow, size, rot, withAlpha(darken(acc, 0.35f), alpha * 3 / 4));
        drawMark(g, cx, cy, size, rot, withAlpha(acc, alpha));

        // Name and prompt under the X; they fade out as soon as Enter is pressed.
        float textA = fade * (1f - clamp01(et / 0.3f));
        if (textA > 0.01f) {
            Matrix3x2fStack pose = g.pose();
            float nameScale = Math.max(1.5f, Math.min(2.5f, height / 130f));
            // Float positions (no int rounding) so the text glides with the X instead of stepping a pixel at a time.
            float nameY = gy + big / 2f + 12f;
            pose.pushMatrix();
            pose.translate(gx, nameY);
            pose.scale(nameScale, nameScale);
            g.centeredText(font, "X Client", 0, 0, withAlpha(0xFFFFFFFF, (int) (255 * textA)));
            pose.popMatrix();
            float pulse = 0.45f + 0.55f * (0.5f + 0.5f * (float) Math.sin(now * 3.2f));
            float promptY = nameY + font.lineHeight * nameScale + 10f;
            pose.pushMatrix();
            pose.translate(gx, promptY);
            g.centeredText(font, "Press Enter", 0, 0, withAlpha(0xFFBFC3CC, (int) (255 * textA * pulse)));
            pose.popMatrix();
        }

        // "Client" fades in beside the X as it lands.
        float wa = clamp01((move - 0.7f) / 0.3f) * fade;
        if (wa > 0.01f) {
            Matrix3x2fStack pose = g.pose();
            float ws = wordScale();
            pose.pushMatrix();
            pose.translate(wordX, wordY);
            pose.scale(ws, ws);
            g.text(font, "Client", 0, 0, withAlpha(0xFFFFFFFF, (int) (255 * wa)), true);
            pose.popMatrix();
        }
    }

    private static int darken(int argb, float k) {
        int r = (int) (((argb >> 16) & 0xFF) * k);
        int gr = (int) (((argb >> 8) & 0xFF) * k);
        int b = (int) ((argb & 0xFF) * k);
        return 0xFF000000 | (r << 16) | (gr << 8) | b;
    }

    /** Soft oval ground shadow, built from a few stacked translucent ellipses. */
    private static void drawGroundShadow(GuiGraphicsExtractor g, int cx, int cy, int rx, int ry) {
        for (int ring = 0; ring < 3; ring++) {
            float grow = 1f - ring * 0.25f;
            int ex = (int) (rx * grow);
            int ey = Math.max(1, (int) (ry * grow));
            for (int dy = -ey; dy <= ey; dy++) {
                float f = (float) dy / ey;
                int half = (int) (ex * Math.sqrt(1f - f * f));
                if (half > 0) g.fill(cx - half, cy + dy, cx + half, cy + dy + 1, 0x26000000);
            }
        }
    }

    private int characterHeight() {
        return (int) (height * 0.55f);
    }

    private int characterFeetY() {
        return (int) (height * 0.9f);
    }

    /** Horizontal centre of the player: off-screen right at k=0, standing spot at k=1. */
    private int characterCenterX(float k) {
        float end = width * 0.80f;
        float start = width + characterHeight() * 0.35f;
        return (int) (start + (end - start) * k);
    }

    private float introTime() {
        if (introStart < 0) return 0f;
        return (Util.getMillis() - introStart) / 1000f;
    }

    private static boolean hasTextures(GameProfile p) {
        return p != null && p.properties() != null && p.properties().containsKey("textures");
    }

    private GameProfile bestProfile() {
        GameProfile own = minecraft.getGameProfile();
        if (hasTextures(own)) return own;
        return skinProfile != null ? skinProfile : own;
    }

    /** (Re)build the skin lookup when a better profile turns up; retry the fetch while missing. */
    private void refreshSkinLookup() {
        GameProfile best = bestProfile();
        if (skin == null || best != lookupProfile) {
            lookupProfile = best;
            skin = minecraft.getSkinManager().createLookup(best, false);
        }
        if (hasTextures(best) || skinFetching) return;
        long now = Util.getMillis();
        if (now < nextSkinFetchAt) return;
        skinFetching = true;
        var id = minecraft.getUser().getProfileId();
        var sessions = minecraft.services().sessionService();
        Thread t = new Thread(() -> {
            try {
                var result = sessions.fetchProfile(id, false);
                if (result != null && hasTextures(result.profile())) {
                    skinProfile = result.profile();
                    skinFetchDelay = 2000;
                } else {
                    nextSkinFetchAt = Util.getMillis() + skinFetchDelay;
                    skinFetchDelay = Math.min(60000, skinFetchDelay * 2);
                }
            } catch (Throwable err) {
                nextSkinFetchAt = Util.getMillis() + skinFetchDelay;
                skinFetchDelay = Math.min(60000, skinFetchDelay * 2);
            } finally {
                skinFetching = false;
            }
        }, "XClient skin fetch");
        t.setDaemon(true);
        t.start();
    }

    private void renderCharacter(GuiGraphicsExtractor g) {
        refreshSkinLookup();
        if (skin == null) return;
        PlayerSkin s = skin.get();
        long now = Util.getMillis();
        float dt = Math.min(0.1f, (now - lastFrame) / 1000f);
        lastFrame = now;

        if (introStart < 0 && gateBusy()) return;
        if (introStart < 0) {
            boolean loaded = s.secure() || !s.body().texturePath().getPath().contains("entity/player/");
            boolean waited = now - openedAt > SKIN_WAIT_MS;
            if (!playIntro) {
                // Back from a sub-menu: already standing there.
                introStart = now - (long) ((WALK_S + TURN_S + WAVE_S) * 1000);
            } else if (loaded || waited) {
                introStart = now;
            } else {
                return;
            }
        }

        // Ease a spin back to the front once it's been left alone for a bit.
        if (!dragging && spin != 0f && now - spinReleasedAt > SPIN_SETTLE_MS) {
            spin = wrapDegrees(spin);
            spin -= spin * Math.min(1f, dt * 3f);
            if (Math.abs(spin) < 0.5f) spin = 0f;
        }

        WavingPlayerModel model = s.model() == PlayerModelType.SLIM ? slimModel : wideModel;
        float t = introTime();

        float k;
        float rotY;
        float bob = 0f;
        model.walkSwing = 0f;
        model.waveLift = 0f;
        model.waveSwing = 0f;
        model.headPitch = 0f;
        model.headRoll = 0f;
        model.breathe = (float) Math.sin(t * 2f) * 0.04f;
        capeModel.lean = 0f;
        capeModel.flap = (float) Math.sin(t * 1.3f) * 1.5f;
        capeModel.sideLean = 0f;

        if (t < WALK_S) {
            float p = t / WALK_S;
            k = easeOut(p);
            rotY = -90f;
            float stride = 0.75f * (1f - p * p * p * 0.85f);
            float w = t * 9f;
            model.walkSwing = (float) Math.sin(w) * stride;
            model.headYaw = (float) Math.sin(t * 1.6f) * 0.12f;
            bob = Math.abs((float) Math.sin(w)) * 2.5f * stride;
            // Cape trails behind while walking, settling as they slow.
            capeModel.lean = 40f * stride;
            capeModel.flap = (float) Math.sin(w * 0.5f) * 4f * stride;
        } else if (t < WALK_S + TURN_S) {
            k = 1f;
            float p = easeInOut((t - WALK_S) / TURN_S);
            rotY = -90f + 70f * p;
            model.headYaw = 0.25f * p;
            capeModel.lean = 8f * (1f - p);
        } else {
            k = 1f;
            rotY = -20f;
            float waveT = t - WALK_S - TURN_S;
            if (waveAgainAt >= 0f && t - waveAgainAt < WAVE_S) {
                waveT = t - waveAgainAt;
            } else if (waveAgainAt >= 0f) {
                waveAgainAt = -1f;
            }
            if (waveT < WAVE_S) {
                float up = easeInOut(Math.min(1f, waveT / 0.3f)) * easeInOut(Math.min(1f, (WAVE_S - waveT) / 0.35f));
                model.waveLift = up;
                model.waveSwing = (float) Math.sin(waveT * 11f) * 0.38f;
                model.headRoll = (float) Math.sin(waveT * 5.5f) * 0.06f * up;
                model.headPitch = -0.08f * up;
                model.headYaw = 0.2f;
            } else {
                model.headYaw = 0.2f + (float) Math.sin(t * 0.6f) * 0.18f;
                model.headPitch = (float) Math.sin(t * 0.45f) * 0.05f;
            }
        }
        model.applyPose();
        capeModel.applyPose();

        int h = characterHeight();
        int w = (int) (h * 0.75f);
        int cx = characterCenterX(k);
        int y1 = characterFeetY() - (int) bob;
        int y0 = y1 - h;
        charX0 = cx - w / 2;
        charX1 = cx + w / 2;
        charY0 = y0;
        charY1 = y1;

        // Ground shadow under their feet; it stays put while they bob.
        int feet = characterFeetY() - (int) (h * 0.09f);
        drawGroundShadow(g, cx, feet, (int) (w * 0.36f), Math.max(2, h / 34));

        float scale = 0.82f * h / 2.125f;
        float yaw = rotY + spin;
        Identifier capeTex = s.cape() != null ? s.cape().texturePath() : null;
        if (XClientTitle.capeRenderer) {
            ((GuiGraphicsAccessor) g).xclienttitle$guiRenderState().addPicturesInPictureState(
                new XPlayerRenderState(model, s.body().texturePath(), capeTex != null ? capeModel : null, capeTex,
                    -4f, yaw, -1.0625f, charX0, y0, charX1, y1, scale, null));
        } else {
            g.skin(model, s.body().texturePath(), scale, -4f, yaw, -1.0625f, charX0, y0, charX1, y1);
        }

        // Name tag once they're standing.
        if (t > WALK_S + TURN_S) {
            String name = minecraft.getGameProfile().name();
            int a = (int) (clamp01((t - WALK_S - TURN_S) / 0.4f) * 255);
            int nw = font.width(name);
            int ny = y0 + h / 20;
            g.text(font, name, cx - nw / 2, ny, withAlpha(0xFFFFFFFF, a), true);
        }
    }

    // ---------------------------------------------------------------- helpers

    private static int withAlpha(int argb, int alpha) {
        return (Math.max(0, Math.min(255, alpha)) << 24) | (argb & 0xFFFFFF);
    }

    private static float wrapDegrees(float deg) {
        float d = deg % 360f;
        if (d >= 180f) d -= 360f;
        if (d < -180f) d += 360f;
        return d;
    }

    private static float frac(float v) {
        return v - (float) Math.floor(v);
    }

    private static float clamp01(float v) {
        return Math.max(0f, Math.min(1f, v));
    }

    private static float easeOut(float t) {
        float c = clamp01(t);
        return 1f - (1f - c) * (1f - c) * (1f - c);
    }

    private static float easeInOut(float t) {
        float c = clamp01(t);
        return c < 0.5f ? 4f * c * c * c : 1f - (float) Math.pow(-2f * c + 2f, 3) / 2f;
    }

    private static int hsv(float h, float s, float v) {
        int i = (int) (h * 6f) % 6;
        float f = h * 6f - (float) Math.floor(h * 6f);
        float p = v * (1 - s), q = v * (1 - f * s), u = v * (1 - (1 - f) * s);
        float r, gr, b;
        switch (i) {
            case 0 -> { r = v; gr = u; b = p; }
            case 1 -> { r = q; gr = v; b = p; }
            case 2 -> { r = p; gr = v; b = u; }
            case 3 -> { r = p; gr = q; b = v; }
            case 4 -> { r = u; gr = p; b = v; }
            default -> { r = v; gr = p; b = q; }
        }
        return ((int) (r * 255) << 16) | ((int) (gr * 255) << 8) | (int) (b * 255);
    }

    /** Centred bold text menu entry; accent colour + side bars on hover. */
    private final class MenuText extends AbstractWidget {
        private final Runnable action;
        private final int index;
        private long hoverStart = -1;

        MenuText(int centerX, int y, String label, Runnable action, int index) {
            super(0, y, XTitleScreen.this.font.width(Component.literal(label).withStyle(st -> st.withBold(true))) + 24, 14,
                Component.literal(label));
            setX(centerX - getWidth() / 2);
            this.action = action;
            this.index = index;
        }

        @Override
        public void onClick(MouseButtonEvent event, boolean doubleClick) {
            action.run();
        }

        @Override
        protected void extractWidgetRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
            float t = (Util.getMillis() - menuBase()) / 1000f - 0.15f - index * 0.07f;
            float in = easeOut(t / 0.4f);
            if (in <= 0f) return;
            boolean hot = isHoveredOrFocused();
            int acc = accentNow();
            Component label = getMessage().copy().withStyle(st -> st.withBold(true));
            int tw = XTitleScreen.this.font.width(label);
            int cx = getX() + getWidth() / 2;
            int ty = getY() + 3 + (int) ((1f - in) * 8f);
            int color = withAlpha(hot ? acc : 0xFFFFFFFF, (int) (in * (hot ? 255 : 230)));
            if (hot) {
                int a = (int) (in * 255);
                g.fill(cx - tw / 2 - 9, getY() + 5, cx - tw / 2 - 5, getY() + 9, withAlpha(acc, a));
                g.fill(cx + tw / 2 + 5, getY() + 5, cx + tw / 2 + 9, getY() + 9, withAlpha(acc, a));
            }
            g.text(XTitleScreen.this.font, label, cx - tw / 2, ty, color, true);
            if (hot) {
                // Underline that grows out from the middle while hovered.
                if (hoverStart < 0) hoverStart = Util.getMillis();
                float grow = easeOut((Util.getMillis() - hoverStart) / 180f);
                int half = (int) (tw / 2f * grow);
                int uy = ty + XTitleScreen.this.font.lineHeight;
                g.fill(cx - half, uy, cx + half, uy + 1, color);
            } else {
                hoverStart = -1;
            }
        }

        @Override
        protected void updateWidgetNarration(NarrationElementOutput output) {
            defaultButtonNarrationText(output);
        }
    }

    /** Vanilla options screen; 26.2 took an extra "from pause menu" flag, 26.3 does not. */
    private void openOptions() {
        try {
            Class<?> cls = Class.forName("net.minecraft.client.gui.screens.options.OptionsScreen");
            for (java.lang.reflect.Constructor<?> c : cls.getConstructors()) {
                Class<?>[] p = c.getParameterTypes();
                Screen next = null;
                if (p.length == 2 && p[0] == Screen.class) next = (Screen) c.newInstance(this, minecraft.options);
                else if (p.length == 3 && p[0] == Screen.class && p[2] == boolean.class) next = (Screen) c.newInstance(this, minecraft.options, false);
                if (next != null) {
                    minecraft.gui.setScreen(next);
                    return;
                }
            }
        } catch (Throwable ignored) {
        }
    }
}
