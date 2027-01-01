/**
 * Wire types, re-exported from the ts-rs output.
 *
 * Import from here, never from `generated/` directly: the generated directory is
 * deleted and rewritten by `scripts/gen-types.sh`, and this barrel is the one
 * place that has to change if a type is renamed.
 */
export type { Arrangement } from "./generated/Arrangement";
export type { Breath } from "./generated/Breath";
export type { Burst } from "./generated/Burst";
export type { Carries } from "./generated/Carries";
export type { CalibrationStep } from "./generated/CalibrationStep";
export type { Chorus } from "./generated/Chorus";
export type { Controls } from "./generated/Controls";
export type { Corner } from "./generated/Corner";
export type { Deleted } from "./generated/Deleted";
export type { ErrorBody } from "./generated/ErrorBody";
export type { ErrorCode } from "./generated/ErrorCode";
export type { Events } from "./generated/Events";
export type { Formants } from "./generated/Formants";
export type { FrameGrid } from "./generated/FrameGrid";
export type { Group } from "./generated/Group";
export type { Kept } from "./generated/Kept";
export type { Knob } from "./generated/Knob";
export type { KnobName } from "./generated/KnobName";
export type { Line } from "./generated/Line";
export type { Loop } from "./generated/Loop";
export type { Mapping } from "./generated/Mapping";
export type { MappingChoice } from "./generated/MappingChoice";
export type { Material } from "./generated/Material";
export type { MoodChoice } from "./generated/MoodChoice";
export type { Noticed } from "./generated/Noticed";
export type { Part } from "./generated/Part";
export type { Partial } from "./generated/Partial";
export type { Partials } from "./generated/Partials";
export type { Pitch } from "./generated/Pitch";
export type { RecordingDetail } from "./generated/RecordingDetail";
export type { RecordingMeta } from "./generated/RecordingMeta";
export type { Refusal } from "./generated/Refusal";
export type { Returns } from "./generated/Returns";
export type { Role } from "./generated/Role";
export type { Round } from "./generated/Round";
export type { ScaleDegree } from "./generated/ScaleDegree";
export type { Scale } from "./generated/Scale";
export type { Sheet } from "./generated/Sheet";
export type { Sheets } from "./generated/Sheets";
export type { Sketch } from "./generated/Sketch";
export type { Source } from "./generated/Source";
export type { SpeakerCorner } from "./generated/SpeakerCorner";
export type { SpeakerCorners } from "./generated/SpeakerCorners";
export type { Strike } from "./generated/Strike";
export type { Stretch } from "./generated/Stretch";
export type { TelemetryEvent } from "./generated/TelemetryEvent";
export type { Texture } from "./generated/Texture";
export type { Verdict } from "./generated/Verdict";
export type { VoiceSummary } from "./generated/VoiceSummary";
export type { Voiceprint } from "./generated/Voiceprint";
