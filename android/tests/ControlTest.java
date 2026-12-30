package org.openfall;

import java.util.List;

public class ControlTest {
    static class Row extends Control {
        final String value;
        final int top;
        Row(int window, String path, String name, String value, int top) {
            this(window,path,name,value,top,"");
        }
        Row(int window, String path, String name, String value, int top, String position) {
            super(window, path, "Button", "", name, "button", position);
            this.value = value;
            this.top = top;
        }
    }

    static void dialogClosed() throws Exception {
        int[] attempts = {0};
        Object[] front = {new Object()};
        Object result = WindowRead.run("tree", () -> false, () -> {
            Object screen = front[0];
            if (++attempts[0] == 1) front[0] = new Object();
            WindowRead.check(screen, front[0]);
            return screen;
        });
        assert result == front[0] && attempts[0] == 2;
        for (String op : List.of("tree", "click", "fill", "picture")) {
            attempts[0] = 0;
            try {
                WindowRead.run(op, () -> false, () -> {
                    attempts[0]++;
                    throw new WindowRead.Changed();
                });
                throw new AssertionError();
            } catch (WindowRead.Changed expected) {
                assert attempts[0] == (op.equals("tree") ? 2 : 1);
            }
        }
        attempts[0] = 0;
        try {
            WindowRead.run("tree", () -> attempts[0] > 0, () -> {
                attempts[0]++;
                throw new WindowRead.Changed();
            });
            throw new AssertionError();
        } catch (WindowRead.Changed expected) { assert attempts[0] == 1; }
    }

    static void resizeDuringProbe() {
        int[] width = {300};
        Runnable check = () -> {
            if (width[0] != 400) throw new IllegalStateException();
        };
        assert !WindowRead.readyForPicture(false, check);
        try {
            WindowRead.readyForPicture(true, check);
            throw new AssertionError();
        } catch (IllegalStateException expected) { }
        width[0] = 400;
        assert WindowRead.readyForPicture(false, check);
        try {
            WindowRead.readyForPicture(false, () -> { throw new SecurityException(); });
            throw new AssertionError();
        } catch (SecurityException expected) { }
    }

    static void scrollInSameWindow() {
        assert WindowRead.stableScan(4, 4, false, -1, false);
        assert WindowRead.stableScan(4, 4, true, 4, true);
        assert !WindowRead.stableScan(4, 5, true, 4, true);
        // A movement between two matching samples also invalidates the pair.
        assert !WindowRead.stableScan(5, 5, true, 4, true);
        assert !WindowRead.needsStableTree(false, false, 500);
        assert WindowRead.needsStableTree(true, false, 500);
        assert WindowRead.needsStableTree(false, true, 500);
        assert WindowRead.needsStableTree(false, false, 149);
    }

    public static void main(String[] args) throws Exception {
        assert WindowRead.current(5,5,5);
        assert !WindowRead.current(5,5,6);
        assert !WindowRead.current(5,6,6);
        assert !WindowRead.current(6,5,6);
        resizeDuringProbe();
        scrollInSameWindow();
        dialogClosed();
        Row save = new Row(7,"0.1","Apply","",200);
        Row field = new Row(7,"0.0","Amount","1",100);
        Row changed = new Row(7,"0.0","Amount","42",100);
        Row raised = new Row(7,"0.1","Apply","",120);
        Row twin = new Row(7,"0.2","Apply","",300);
        List<Row> seen = List.of(field,save);
        assert Control.find(seen,List.of(changed,save),"0.1") == save;
        assert Control.find(seen,List.of(changed,raised),"0.1") == raised;
        assert Control.find(seen,List.of(raised),"0.1") == raised;
        assert Control.find(seen,List.of(twin),"0.1") == null;
        assert Control.find(seen,List.of(save,twin),"0.1") == null;
        assert Control.find(List.of(save,twin),seen,"0.1") == null;
        assert Control.find(seen,List.of(field),"0.1") == null;
        assert Control.find(seen,List.of(new Row(8,"0.1","Apply","",200)),"0.1") == null;
        Row first = new Row(7,"0.1","Remove","",100,"/1,0");
        Row recycled = new Row(7,"0.1","Remove","",100,"/2,0");
        assert Control.find(List.of(first),List.of(recycled),"0.1") == null;
        Control send = new Control(7,"0.1","Button","action","Send","button","");
        for (Control other : List.of(
            new Control(7,"0.1","Button","action","Delete","button",""),
            new Control(7,"0.1","Button","other","Send","button",""),
            new Control(7,"0.1","Link","action","Send","button","")))
            assert Control.find(List.of(send),List.of(other),"0.1") == null;
    }
}
