package com.xclienthud.particles;

/**
 * How many of one kind of particle you see, from fewest to most (the order the slider shows them).
 * The constant names are what the config file stores, so they stay the same even though the
 * labels changed.
 */
public enum ParticleLevel {
	NONE("Off", "Off: you won't see this particle at all", 0xFFE04848, 0.7F),
	DECREASED("Less", "Less: only about 1 in 3 show up", 0xFFF0B030, 0.85F),
	NORMAL("Normal", "Normal: the same as plain Minecraft", 0xFFD0D0D0, 1.0F),
	FULL("More", "More: 3x as many particles as normal", 0xFF55DD55, 1.25F);

	/** Extra copies spawned for each particle on {@link #FULL}. */
	public static final int FULL_EXTRA_COPIES = 2;
	/** Chance a particle still shows up on {@link #DECREASED}. */
	public static final double DECREASED_CHANCE = 1.0 / 3.0;

	public final String label;
	public final String help;
	public final int color;
	/** Pitch of the click when you pick it: low for Off, high for More. */
	public final float clickPitch;

	ParticleLevel(final String label, final String help, final int color, final float clickPitch) {
		this.label = label;
		this.help = help;
		this.color = color;
		this.clickPitch = clickPitch;
	}
}
