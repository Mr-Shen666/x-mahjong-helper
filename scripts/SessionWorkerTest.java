package com.xmahjong.helper.webview;

import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

public final class SessionWorkerTest {
    private static void require(boolean ok) {
        if (!ok) throw new AssertionError();
    }

    private static void await(CountDownLatch latch) {
        try {
            require(latch.await(5, TimeUnit.SECONDS));
        } catch (InterruptedException interrupted) {
            throw new AssertionError(interrupted);
        }
    }

    public static void main(String[] args) {
        var worker = new SessionWorker(2);
        var started = new CountDownLatch(1);
        var resume = new CountDownLatch(1);
        var closed = new CountDownLatch(1);
        var events = new ArrayList<String>();
        require(worker.frame(() -> {
            started.countDown();
            await(resume);
            events.add("running frame");
        }));
        await(started);
        require(worker.frame(() -> events.add("stale frame")));
        require(!worker.frame(() -> events.add("over capacity")));
        require(worker.submit(() -> events.add("model transfer")));
        worker.shutdown(() -> {
            events.add("cleanup");
            closed.countDown();
        });
        worker.shutdown(() -> events.add("duplicate cleanup"));
        require(!worker.submit(() -> events.add("late model")));
        require(!worker.frame(() -> events.add("late frame")));
        resume.countDown();
        await(closed);
        require(events.equals(List.of("running frame", "model transfer", "cleanup")));
    }
}
