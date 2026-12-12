package com.xmahjong.helper.webview;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Semaphore;

/** Serializes ownership transfers with shutdown. Only frame work is droppable. */
final class SessionWorker {
    private final ExecutorService executor = Executors.newSingleThreadExecutor(task -> {
        Thread thread = new Thread(task, "XMahjongCoreWorker");
        thread.setDaemon(true);
        return thread;
    });
    private final Semaphore slots;
    private volatile boolean closed;

    SessionWorker(int capacity) {
        slots = new Semaphore(capacity);
    }

    synchronized boolean submit(Runnable task) {
        if (closed) return false;
        executor.execute(task);
        return true;
    }

    synchronized boolean frame(Runnable task) {
        if (closed || !slots.tryAcquire()) return false;
        executor.execute(() -> {
            try {
                if (!closed) task.run();
            } finally {
                slots.release();
            }
        });
        return true;
    }

    synchronized void shutdown(Runnable cleanup) {
        if (closed) return;
        closed = true;
        executor.execute(cleanup);
        executor.shutdown();
    }
}
