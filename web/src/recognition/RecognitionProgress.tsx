import { lasting } from "../lasting.js";
import type { Progress } from "./models.js";

// spec: DIC#recognition-in-the-browser
/** How far through some sound a model is, and how long the rest should take. */
export function RecognitionProgress(props: { progress: Progress }) {
  const left = () => {
    const { took, through, length } = props.progress;
    return (took / through) * (length - through);
  };
  return (
    <div class="recognising">
      <progress
        aria-label="How far through the sound"
        max={props.progress.length}
        value={props.progress.through}
      />
      <span class="hint">
        {lasting(props.progress.through)} of {lasting(props.progress.length)}
        {props.progress.through > 0
          ? `, about ${lasting(left())} left`
          : `, ${lasting(props.progress.took)} so far`}
      </span>
    </div>
  );
}

const WHAT = { tidy: "Tidying", rework: "Reworking", sort: "Finding notes" };

// spec: DIC#tidying-with-a-model
export function ChangingProgress(props: { how: "tidy" | "rework" | "sort"; share: number }) {
  const what = () => WHAT[props.how];
  return (
    <div class="recognising">
      <progress aria-label={what()} max={1} value={props.share} />
      <span class="hint">
        {what()}, {Math.floor(props.share * 100)}% done
      </span>
    </div>
  );
}
