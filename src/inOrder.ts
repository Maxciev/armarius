/**
 * Calls made one after the other, in the order they were asked: each starts once the one before
 * is answered, whether it succeeded or failed. For the commands that write a small file and that
 * the window may send again before the first is answered (a place saved at each page turned):
 * they run off the window's thread, where nothing else would keep them in order.
 */
export function inOrder(): <T>(call: () => Promise<T>) => Promise<T> {
  let last: Promise<unknown> = Promise.resolve();
  return (call) => {
    const next = last.then(call, call);
    // (the failure is the caller's, in `next`: the line only goes on)
    last = next.catch(() => {});
    return next;
  };
}
