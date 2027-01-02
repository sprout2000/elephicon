import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useCallback, useEffect, useReducer } from "react";

import { Dropzone } from "./Dropzone";
import { Message } from "./Message";
import { isLinux } from "./platform";

import "typeface-roboto";
import "./App.scss";

type State = {
  log: string;
  ico: boolean;
  drag: boolean;
  desktop: boolean;
  loading: boolean;
  result: "failed" | "success" | null;
};

type Converted = {
  filename: string;
  desktop: boolean;
};

const reducer = (state: State, newState: Partial<State>) => ({
  ...state,
  ...newState,
});

const initialState: State = {
  log: "",
  ico: true,
  drag: false,
  result: null,
  desktop: true,
  loading: false,
};

export const App = () => {
  const [state, dispatch] = useReducer(reducer, initialState);

  const convert = useCallback(
    async (filepath: string) => {
      dispatch({ loading: true });

      try {
        const { filename, desktop } = await invoke<Converted>("convert", {
          filepath,
          ico: state.ico,
        });
        dispatch({ log: filename, desktop, result: "success", loading: false });
      } catch (reason) {
        dispatch({ log: `${reason}`, result: "failed", loading: false });
      }
    },
    [state.ico],
  );

  const handleContextMenu = useCallback(
    (e: React.MouseEvent<HTMLDivElement>) => {
      e.preventDefault();
      // Linux has a menu bar instead.
      if (!isLinux) invoke("show_context_menu");
    },
    [],
  );

  const handleClickOS = useCallback(() => {
    if (state.loading) return;
    dispatch({ ico: !state.ico });
  }, [state.loading, state.ico]);

  const handleClickOpen = useCallback(async () => {
    if (state.loading) return;

    const filepath = await invoke<string | null>("open_dialog");
    if (filepath) convert(filepath);
  }, [state.loading, convert]);

  const handleClickBack = useCallback(() => {
    dispatch({ drag: false, result: null, log: "" });
  }, []);

  useEffect(() => {
    const unlisten = listen("menu-open", handleClickOpen);

    return () => {
      unlisten.then((fn) => fn());
    };
  }, [handleClickOpen]);

  useEffect(() => {
    // Files can only be dropped while the drop zone is shown.
    if (state.loading || state.result) return;

    const unlisten = getCurrentWebview().onDragDropEvent(({ payload }) => {
      dispatch({ drag: payload.type === "enter" || payload.type === "over" });
      if (payload.type === "drop" && payload.paths.length > 0) {
        convert(payload.paths[0]);
      }
    });

    return () => {
      unlisten.then((fn) => fn());
    };
  }, [state.loading, state.result, convert]);

  return (
    <main className="container" onContextMenu={handleContextMenu}>
      {!state.result ? (
        <Dropzone
          ico={state.ico}
          drag={state.drag}
          loading={state.loading}
          onClickOS={handleClickOS}
          onClickOpen={handleClickOpen}
        />
      ) : (
        <Message
          log={state.log}
          result={state.result}
          desktop={state.desktop}
          onClickBack={handleClickBack}
        />
      )}
    </main>
  );
};
