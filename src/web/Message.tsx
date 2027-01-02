import { memo } from "react";

import { ArrowUndo } from "./ArrowUndo";
import { dragRegion } from "./platform";

type Props = {
  log: string;
  desktop: boolean;
  result: "failed" | "success";
  onClickBack: () => void;
};

export const Message = memo((props: Props) => {
  return (
    <section aria-label="Result" className="drop-message-zone" {...dragRegion}>
      <div className="text" {...dragRegion}>
        {props.result === "success"
          ? "Successfully Completed!"
          : "Something went wrong..."}
      </div>
      {props.result === "success" ? (
        <div className="result">
          <div className="filename">{props.log}</div>
          was created
          {props.desktop ? " on your desktop" : " in the current folder"}.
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
