export const SHARED_FINGERPRINT = "9dc8078fb06cdc906d4d13e06f05a915311d6f6d2de33260462faa501987088b";
export const SCENE_SHAPE_BYTES = 88;
export const VIEW_ROW_BYTES = 152;
export const ASK_ROW_BYTES = 32;
export const SCENE_SHAPE = { code: 0, index: 8, x: 16, y: 24, width: 32, height: 40, angle: 48, colour: 56, depth: 64, textOffset: 72, textLength: 80 } as const;
export const VIEW_ROW = { kind: 0, parent: 8, action: 16, textOffset: 24, textLength: 32, colour: 40, background: 48, size: 56, padding: 64, spacing: 72, radius: 80, weight: 88, width: 96, height: 104, grow: 112, flags: 120, border: 128, hintOffset: 136, hintLength: 144 } as const;
export const ASK_ROW = { field: 0, number: 8, textOffset: 16, textLength: 24 } as const;
