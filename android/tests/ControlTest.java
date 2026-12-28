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

    public static void main(String[] args) {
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
