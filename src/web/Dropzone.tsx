import { memo } from "react";

import { Elephant } from "./Elephant";
import { LogoApple } from "./LogoApple";
import { LogoWindows } from "./LogoWindows";
import { dragRegion } from "./platform";

type Props = {
  ico: boolean;
  drag: boolean;
  loading: boolean;
  onClickOS: () => void;
  onClickOpen: () => Promise<void>;
};

export const Dropzone = memo((props: Props) => {
  return (
    <section
      aria-label="Drop zone"
      className="drop-message-zone"
      {...dragRegion}
    >
      <button
        type="button"
        aria-label="Select a PNG or SVG file"
        onClick={props.onClickOpen}
        className={
          props.drag
            ? "elephant ondrag"
            : props.loading
              ? "elephant loading"
              : "elephant"
        }
      >
        <Elephant />
      </button>
      <div
        className={props.drag || props.loading ? "text loading" : "text"}
        {...dragRegion}
      >
        Drop your PNGs or SVGs here...
      </div>
      <div className="switch">
        <button
          type="button"
          aria-pressed={props.ico}
          className={
            props.loading || props.drag
              ? "icon-container loading"
              : props.ico
                ? "icon-container"
                : "icon-container unchecked"
          }
          onClick={props.onClickOS}
        >
          <span className="icon windows">
            <LogoWindows />
          </span>
          <span>ICO</span>
        </button>
        <button
          type="button"
          aria-pressed={!props.ico}
          className={
            props.loading || props.drag
              ? "icon-container loading"
              : props.ico
                ? "icon-container unchecked"
                : "icon-container"
          }
          onClick={props.onClickOS}
        >
          <span className="icon apple">
            <LogoApple />
          </span>
          <span>ICNS</span>
        </button>
      </div>
    </section>
  );
});

Dropzone.displayName = "Dropzone";
