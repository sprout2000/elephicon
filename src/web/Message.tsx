import { memo } from "react";

import { ArrowUndo } from "./ArrowUndo";
import { dragRegion } from "./platform";

type Props = {
  log: string;
  desktop: boolean;
  result: "failed" | "success";
  onClickBack: () => void;
};

/** The number of characters at the end that are always shown. */
const TAIL_LENGTH = 14;

const segmenter = new Intl.Segmenter();

/** Shortens long names in the middle, so that the extension stays visible. */
const Filename = ({ name }: { name: string }) => {
  // Characters can consist of several code points.
  const characters = Array.from(segmenter.segment(name), (s) => s.segment);

  return (
    <div className="filename" title={name}>
      <span className="head">{characters.slice(0, -TAIL_LENGTH).join("")}</span>
      <span>{characters.slice(-TAIL_LENGTH).join("")}</span>
    </div>
  );
};

export const Message = memo((props: Props) => {
  return (
    <section aria-label="Result" className="drop-message-zone" {...dragRegion}>
      <div className="text" {...dragRegion}>
        {props.result === "success"
          ? "Conversion complete!"
          : "Something went wrong..."}
      </div>
      {props.result === "success" ? (
        <div className="result">
          <Filename name={props.log} />
          was saved
          {props.desktop
            ? " to your desktop"
            : " in the same folder as the original image"}
          .
        </div>
      ) : (
        <div className="result">
          <div className="error">{props.log}</div>
        </div>
      )}
      <div className="switch">
        <button
          type="button"
          className="back-container"
          onClick={props.onClickBack}
        >
          <span className="icon undo">
            <ArrowUndo />
          </span>
          <span>Back</span>
        </button>
      </div>
    </section>
  );
});

Message.displayName = "Message";
