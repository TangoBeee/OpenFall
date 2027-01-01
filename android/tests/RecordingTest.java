package org.openfall;

import java.util.Arrays;

public final class RecordingTest {
    private static void check(boolean ok) { if (!ok) throw new AssertionError(); }

    public static void main(String[] args) {
        check(RecordingRequest.parse("record my screen",false).kind() == RecordingRequest.Kind.START);
        check(RecordingRequest.parse("record my screen for 20 seconds",false).seconds() == 20);
        check(RecordingRequest.parse("record my screen for ٢٠ seconds with my voice",false).mic());
        check(RecordingRequest.parse("record my screen for ٢٠ seconds",false).seconds() == 20);
        check(RecordingRequest.parse("Could you record my screen for twenty seconds please",false).seconds() == 20);
        check(RecordingRequest.parse("record my screen for ninety nine minutes",false).seconds() == 600);
        check(RecordingRequest.parse("Record while you open Paper Garden.",false).task().equals("open Paper Garden"));
        check(RecordingRequest.parse("record this with my voice",false).mic());
        check(!RecordingRequest.parse("record this",false).mic());
        check(RecordingRequest.parse("stop recording",false).kind() == RecordingRequest.Kind.STOP);
        check(RecordingRequest.parse("Send it.",true).kind() == RecordingRequest.Kind.SHARE);
        check(RecordingRequest.parse("share it",true).kind() == RecordingRequest.Kind.SHARE);
        check(RecordingRequest.parse("show the recording",false).kind() == RecordingRequest.Kind.SHOW);
        for (String verb : new String[]{"show","open","play","send","share"}) {
            check(RecordingRequest.parse(verb + " it",false) == null);
            check(RecordingRequest.parse(verb + " it",true) != null);
            check(RecordingRequest.parse(verb + " the recording",false) != null);
        }
        for (String words : new String[]{"do not record my screen","record my screen for 0 seconds",
                "record my screen for 20 seconds then delete it","send it to Charlie","tell me how to record my screen",
                "stop","please share it with my team"}) check(RecordingRequest.parse(words,false) == null);

        // Room talk must not bypass the heard-request filter to start a recording;
        // only stopping an active recording works immediately without addressing Openfall.
        for (String startWords : new String[]{"record this","record my screen","start a screen recording","record this with my voice"}) {
            check(!RecordingRequest.heardImmediate(startWords,false));
            check(!RecordingRequest.heardImmediate(startWords,true));
        }
        for (String stopWords : new String[]{"stop recording","stop the recording","finish recording","end my screen recording"}) {
            check(!RecordingRequest.heardImmediate(stopWords,false));
            check(RecordingRequest.heardImmediate(stopWords,true));
        }
        check(!RecordingRequest.heardImmediate("hello there",true));

        RecordingState declined = new RecordingState(0);
        check(!declined.run(0) && declined.stop() && !declined.approve());
        declined.finish();
        check(!declined.stop() && !declined.run(0));

        RecordingState cancelledStartup = new RecordingState(0);
        check(cancelledStartup.approve() && cancelledStartup.stop() && !cancelledStartup.run(20));
        cancelledStartup.finish();
        check(cancelledStartup.phase == RecordingState.Phase.DONE);

        RecordingState timed = new RecordingState(20);
        check(timed.approve() && !timed.approve() && timed.run(500));
        check(!timed.expired(20499,0,false) && timed.expired(20500,0,false));
        check(!timed.timeLimitReached(20500));
        check(timed.expired(600,0,true));
        check(timed.expired(600,RecordingState.MAX_BYTES,false));
        check(!timed.expired(600,RecordingState.MAX_BYTES-1,false));
        check(timed.stop() && !timed.stop() && !timed.run(900));
        timed.finish();
        check(timed.phase == RecordingState.Phase.DONE);

        RecordingState task = new RecordingState(0);
        check(task.approve() && task.run(100));
        check(!task.expired(600099,0,false) && task.expired(600100,0,false));
        check(!task.timeLimitReached(600099) && task.timeLimitReached(600100));
        task.taskEnded(1000);
        check(!task.timeLimitReached(600100));
        task.taskEnded(1500);
        check(!task.expired(1999,0,false) && task.expired(2000,0,false));
        check(Arrays.equals(RecordingState.size(1080,2400),new int[]{864,1920}));
        check(Arrays.equals(RecordingState.size(2400,1080),new int[]{1920,864}));
        check(Arrays.equals(RecordingState.size(701,899),new int[]{700,898}));
        System.out.println("RecordingTest passed");
    }
}
