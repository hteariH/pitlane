type DragDrop = { type: "enter"; paths: string[] } | { type: "over" } | { type: "drop"; paths: string[] } | { type: "leave" };
type Handler = (event: { payload: DragDrop }) => void;

const handlers = new Set<Handler>();

/** Stand-in for `getCurrentWebview()`; tests fire drag-and-drop with `emitDragDrop`. */
export const webviewMock = {
  onDragDropEvent: (handler: Handler) => {
    handlers.add(handler);
    return Promise.resolve(() => {
      handlers.delete(handler);
    });
  },
};

export const hasDragDropListener = () => handlers.size > 0;

export function emitDragDrop(payload: DragDrop) {
  for (const handler of [...handlers]) handler({ payload });
}
