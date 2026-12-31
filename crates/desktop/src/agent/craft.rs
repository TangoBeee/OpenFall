//! Handwork: pictures drawn in an app, and typing what is shown. When a request is about that, and
//! what the model is told then. Nobody else has to read it.

/// The words of a request in small letters, each between two spaces.
fn words(text: &str) -> String {
    let t: String = text.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    format!(" {} ", t.split_whitespace().collect::<Vec<_>>().join(" "))
}
fn any(text: &str, of: &[&str]) -> bool { of.iter().any(|w| text.contains(&format!(" {w} "))) }

/// Is all that `lost` was to draw in `drawn` too: the same kinds of shapes in the same colours, wherever they are?
pub fn same_things(lost: &str, drawn: &str) -> bool {
    let words = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.starts_with(char::is_alphabetic)).map(str::to_owned).collect::<Vec<_>>();
    let mut there = words(drawn);
    words(lost).iter().all(|w| there.iter().position(|t| t == w).map(|i| { there.swap_remove(i); }).is_some())
}
#[test]
fn what_was_refused_is_drawn_after_all() {
    assert!(same_things("triangle 8 42 50 8 92 42 red", "rect 15 40 70 50 yellow\ntriangle 10 40 50 5 90 40 red"));
    assert!(!same_things("triangle 8 42 50 8 92 42 red", "rect 15 40 70 50 yellow"));
    assert!(!same_things("rect 1 1 5 5 blue rect 8 8 5 5 blue", "rect 1 1 5 5 blue"));
}

/// Is this a place to draw in, by its title or by what the request calls it?
pub fn place(title: &str) -> bool {
    let t = words(title);
    ["paint", "draw", "sketch", "canvas", "whiteboard", "blackboard", "doodle"].iter().any(|w| t.split(' ').any(|have| have.contains(w)))
}

/// A picture that is to be drawn for real in an app. Marks on top of the screen, as in "circle the
/// total" or "draw an arrow at Save", are something else. `here`: a drawing app is in front.
pub fn draws(request: &str, here: bool) -> bool {
    let r = words(request);
    let all: Vec<&str> = r.split_whitespace().collect();
    // As something to do, and not "open paint", "my drawing" or "the game was a draw".
    let at = all.iter().enumerate().position(|(i, w)| {
        let (before, next) = (i.checked_sub(1).map_or("", |i| all[i]), all.get(i + 1).copied().unwrap_or_default());
        let doing = matches!(*w, "draw" | "paint" | "sketch" | "doodle" | "drawing" | "painting" | "sketching") && !next.is_empty()
            && !matches!(before, "open" | "launch" | "in" | "a" | "the" | "my" | "your" | "this" | "that" | "of" | "called" | "named" | "use" | "using" | "with" | "delete" | "new")
            // "Start my old paint": the app, with a word before its name.
            && !(*w == "paint" && all[i.saturating_sub(3)..i].iter().any(|w| matches!(*w, "open" | "launch" | "start" | "run" | "use")))
            && !matches!(next, "app" | "and" | "then" | "up" | "money" | "cash" | "attention" | "conclusions" | "cards" | "near" | "tool" | "board" | "page" | "page's");
        let odd = all[(i + 1).min(all.len())..].iter().take(3).any(|w| matches!(*w, "card" | "cards" | "conclusion" | "curtains" | "blinds" | "lots" | "breath" | "salary"));
        doing && !odd || matches!(*w, "drawing" | "painting" | "sketch" | "picture") && matches!(next, "of") && all[..i].iter().any(|w| matches!(*w, "make" | "create" | "do" | "draw" | "paint"))
    });
    let Some(at) = at else {
        // "Fill the canvas yellow": in such an app that is work with its tools too.
        return (here || any(&r, &["canvas"])) && (any(&r, &["fill", "colour", "color", "erase", "shade", "strokes", "stroke"]) || recolours(request) || adds(&r));
    };
    let rest = format!(" {} ", all[at + 1..].join(" "));
    // Words for what a control is: then it is about that one.
    let control = any(&rest, &["button", "buttons", "icon", "menu", "tab", "link", "field", "toolbar", "tool", "checkbox", "setting"]);
    let near = any(&rest, &["around", "under", "over", "at", "to", "between", "beside", "near", "next", "above", "below", "through", "pointing", "towards", "where"]);
    let place = here || place(request) && !(place(all[at]) && !place(&[&all[..at], &all[at + 1..]].concat().join(" ")));
    let plain = any(&rest, &["arrow", "arrows", "box", "circle", "circles", "line", "rectangle", "square", "oval", "ellipse", "frame", "underline", "cross", "mark"]);
    let mark = near && (control || plain && !place);
    !mark && (place || !plain)
}

/// "Add a smiley face to the circle", "give the cat a hat", "put a moon in the sky": in a drawing app
/// that is to be drawn. A page, a layer or a text is not.
fn adds(r: &str) -> bool {
    let all: Vec<&str> = r.split_whitespace().collect();
    let new = |w: &&str| matches!(*w, "a" | "an" | "some" | "another" | "one" | "two" | "three" | "four" | "five" | "more" | "few" | "the");
    let at = all.iter().position(|w| matches!(*w, "add" | "put" | "place" | "give"));
    at.is_some_and(|i| if all[i] == "give" { all[i + 1..].iter().skip(1).any(|w| matches!(*w, "a" | "an" | "some" | "two" | "three")) } else { all.get(i + 1).is_some_and(new) })
        && !any(r, &["page", "pages", "layer", "layers", "text", "title", "heading", "label", "word", "words", "name", "note", "notes", "sticky", "comment", "comments", "image", "images", "photo", "photos", "file", "files", "folder", "link", "frame", "slide", "slides", "card", "cards", "member", "members", "user", "users",
            "guest", "tab", "tabs", "bookmark", "bookmarks", "favorites", "favourites", "cart", "basket", "list", "calendar", "reminder", "extension", "plugin", "template", "row", "column", "table", "chart", "colour", "color", "button", "look", "try", "minute", "hand"])
}

/// Is it to go beside, on or in a thing of the picture? "In the corner" is only a place on the paper.
pub fn at_a_thing(request: &str) -> bool {
    let r = words(request);
    if any(&r, &["next to", "beside", "near", "left of", "right of", "above", "below", "under", "underneath", "beneath", "over", "behind", "in front of", "on top of", "around", "inside", "between"]) || r.starts_with(" give ") { return true; }
    let all: Vec<&str> = r.split_whitespace().collect();
    all.windows(3).any(|w| matches!(w[0], "to" | "in" | "on" | "at" | "into" | "onto") && matches!(w[1], "the" | "my" | "that" | "this")
        && !matches!(w[2], "top" | "bottom" | "left" | "right" | "upper" | "lower" | "middle" | "centre" | "center" | "corner" | "sky" | "background" | "canvas" | "paper" | "page" | "sheet" | "picture" | "drawing" | "app" | "web" | "browser" | "internet" | "computer" | "screen" | "mac" | "same" | "style"))
}

/// Parts of a picture that is there already are to get another colour: "make the roof red", "fill the
/// circle with yellow". Not where something new is to be drawn.
pub fn in_bands(request: &str) -> bool {
    request.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| ["flag", "flags", "stripe", "stripes", "striped", "band", "bands", "rectangle", "rectangles", "box", "boxes", "chart", "table", "grid", "plan", "map", "diagram"].contains(&w))
}
pub fn recolours(request: &str) -> bool {
    let r = words(request);
    let new = any(&r, &["draw", "sketch", "add", "doodle", "create", "drawing", "put", "write", "paint a", "paint an", "paint me", "make a", "make an"]);
    let named = r.split_whitespace().any(|w| w.len() > 2 && crate::engine::session::is_colour(w));
    !new && (named && any(&r, &["make", "turn", "change", "set", "paint", "colour", "color", "fill", "should be", "give", "recolour", "recolor", "shade"]) || any(&r, &["colour", "color", "recolour", "recolor", "fill"]) && any(&r, &["the", "it", "them", "every", "all", "each", "in"]) && !any(&r, &["colour of the brush", "color of the brush", "brush", "pen", "pencil"]))
}

/// "Paint the house", without a colour: one that stands there already gets its colours. On empty paper
/// it is a picture to draw.
pub fn paints_it(request: &str) -> bool {
    let r = words(request);
    let what = ["the", "my", "this", "that", "it", "them", "these", "those", "every", "all", "both", "everything"];
    let paints = ["paint", "colour", "color", "shade", "colour in", "color in"].iter().any(|p| what.iter().any(|w| r.contains(&format!(" {p} {w} "))));
    paints && !any(&r, &["draw", "sketch", "add", "doodle", "create", "drawing", "put", "write"]) && !recolours(request)
}

/// Is the picture all that is asked for? "And save it as cat.png" goes on after that.
pub fn nothing_else(request: &str) -> bool {
    !any(&words(request), &["save", "export", "download", "send", "share", "upload", "print", "post", "email", "mail", "publish", "name it", "call it", "rename", "close", "undo", "then", "afterwards", "after that", "copy", "attach", "message", "submit", "sign it", "quit"])
}

/// Not one part of it, but all of a thing: "color in the whole house".
pub fn all_of_it(request: &str) -> bool {
    any(&words(request), &["whole", "all", "entire", "everything", "every", "each", "fully", "completely", "color in", "colour in", "color it", "colour it", "color the house", "colour the house", "drawing", "picture"])
}

/// The same line on top of itself has a reason: "make it thicker", "go over it again".
pub fn goes_over(request: &str) -> bool { any(&words(request), &["again", "twice", "over", "thicker", "bolder", "darker", "stronger", "trace", "retrace", "repeat"]) }

/// Is this a page to practise typing on, by its title?
pub fn typing(title: &str) -> bool {
    let t = words(title);
    any(&t, &["typing", "type"]) && any(&t, &["test", "tests", "speed", "game", "games", "practice", "race", "races", "lesson", "lessons", "tutor", "exercise", "exercises", "wpm"])
}

/// Is it about a test, or about typing? With a page full of single words that is enough.
pub fn tested(request: &str) -> bool { any(&words(request), &["test", "tests", "typing", "wpm"]) }

/// Typing what a page shows: a typing test, or "type what you see". `here`: such a page is in front,
/// so that "do the 30 second test" is enough, whatever the site is called.
pub fn copies(request: &str, here: bool) -> bool {
    let r = words(request);
    let test = any(&r, &["typing test", "typing tests", "typing speed", "typing speed test", "typing game", "typing race", "type test", "typing exercise", "typing practice"])
        || here && any(&r, &["test", "tests", "play", "game", "race", "round", "practice", "practise", "typing", "lesson", "exercise", "wpm", "words per minute"]);
    let shown = any(&r, &["shown", "shows", "displayed", "you see", "i see", "on screen", "on the screen", "on this page", "on the page", "appear", "appears", "that come", "that comes", "there"]);
    test || any(&r, &["type", "typing", "retype"]) && shown && any(&r, &["what", "whatever", "words", "text", "paragraph", "sentence", "sentences", "passage", "everything", "letters", "line", "lines"])
}

/// The request itself says that the place to draw in has to be opened first.
pub fn opens(request: &str) -> bool {
    let r = words(request);
    any(&r, &["open", "launch", "start", "go to", "find"]) && any(&r, &["app", "application", "program", "website", "site", "web", "whiteboard", "canvas", "paint"]) || any(&r, &["online", "on web", "on the web", "on a website", "in the browser", "in a browser"])
}

/// Said instead of how to draw as long as there is nothing to draw in.
pub const OPENING: &str = "DRAWING. Nothing to draw in is open yet, so that comes first. Reply with one line only: goto \"address\" of a drawing website where one can draw at once, without an account, or open \"App\" where the person named one. How to draw, and a screenshot of it, follow by themselves.";

/// Said once when a picture is to be drawn.
pub const DRAWING: &str = r##"DRAWING. This is a picture to draw for real with the app's own tools. (The usual draw command only marks the screen: do not use it.)
sketch x y w h "shapes"   x y w h is a box in pixels of the last screenshot, inside the drawing area. The shapes, separated by ; are on a grid from 0 0 (top left of that box) to 100 100 (bottom right):
rect x y w h | circle x y r | ellipse x y rx ry (x y is the middle) | triangle x y x y x y | poly x y x y x y (closed if it ends where it began) | line x1 y1 x2 y2 | a curve as a path: M 10 60 Q 50 20 90 60 or with C, closed with Z | back (the whole background)
fill x y colour (gives another colour to one closed area that is in the picture already; never draw a shape again for that).
End each shape with its colour, a name or #rrggbb: a closed shape is filled with it inside a dark outline, a line is drawn in it. Later shapes are in front of earlier ones, like paper on paper. sketch chooses the pencil, the fill tool and the colours by itself: click none of them.
Do all of it in this one reply, without look. For every object write two lines. First one that starts with # and plans it: from which side it is seen (animals and vehicles from the side, faces from the front), then each part from top to bottom with its place on the grid, across and down, what it touches and what it is centred on. Before the first sketch write one line that shares out the free area, as "# boxes: house 40 200 480 400, tree 540 240 190 360, sun 750 140 140 140": every thing gets a box of its own, in pixels, beside the others and never the whole area, as large as fits. Only a single thing may have all of it. Things that touch, ride, sit on or hold each other are ONE thing with one box and one sketch line, so that they really meet: what sits has its bottom on the seat, what holds has its paws or hands on what it holds. Nothing floats: every part has its root well inside the part it belongs to (a handlebar on its fork, legs in the body). What grows out from behind comes FIRST: tail, ears, fins, far legs; then the body or head over their roots.
Living things are made of curves, never of plain ellipses alone: draw body, neck and chest as one closed path with C curves, and tails, arms and legs as closed tapering paths, also with C. A rider sits upright on the back, one leg down its side. An animal on four legs has a thick neck that grows out of the front of the body and carries the head, and four legs down to the ground, two at the front and two at the back. Give the head its true size and the marks one knows it by: pointed ears that grow out of the head, eyes with pupils, nose, mouth, whiskers, paws, fins, stripes. Then the head over the body, and the face last. Something seen from the side has one eye.
Straight and level is right for buildings and machines. Rays, whiskers, spokes, grass and strings are lines, a few each. A tree has a crown of three or more overlapping circles or a wavy closed path, a roof hangs over its walls, windows have a cross, a door has a knob.
Keep all of it between 4 and 96 of the box, and use most of the free area. What fills the background (sky, sea, ground, wall) is the FIRST sketch line of all, and named first in # boxes: written later it paints over everything. First the big shapes, then the details that make it easy to recognize. 14 to 30 shapes in all, none of them twice, in natural colours that differ from what is behind them.
A plain request ("a red rectangle", "two strokes") gets just that and nothing else. A stroke of a pencil or brush is a line or a curve. To undo, use the app's own Undo. Shapes without a colour are drawn with the tool that is chosen in the app.
If no app for drawing is in front, open one first; the screenshot of it comes by itself.
Example, for "draw a cat on a stool at night" with free area 300 100 600 440:
# boxes: cat on its stool 330 110 300 430, moon 740 120 120 120
# cat on a stool, one thing: seat 12-88 across, 67-75 down, legs to 100. Cat facing us: tail and ears first, their roots inside body and head; body 20-77 across, 25-67 down, its bottom on the seat; then the leg, then the head 45-83 across, 7-34 down, over body and ears; face and whiskers last
sketch 330 110 300 430 "rect 22 74 9 26 #8a5a34; rect 69 74 9 26 #8a5a34; rect 26 85 48 4 #8a5a34; rect 12 67 76 8 #a9713f; M 26 64.4 C 4 67.2 0 49 10 39.2 C 16 40.6 10 56 32 57.4 Z #d9822b; triangle 47 19.6 49 2.8 63 11.2 #d9822b; triangle 66 11.2 80 2.8 81 19.6 #d9822b; M 60 26.6 C 74 37.8 77 54.6 74 66.5 L 30 66.5 C 18 54.6 28 36.4 50 25.2 Z #e8963c; M 32 66.5 C 24 51.8 48 43.4 55 54.6 C 58 61.6 54 66.5 50 66.5 Z #d9822b; M 61 43.4 C 59 53.2 61 60.2 59 67.2 L 74 67.2 C 77 56 76 49 73 40.6 Z #e8963c; circle 64 20.3 14 #e8963c; circle 57 18.9 2.4 white; circle 57.5 18.9 1.2 black; circle 71 18.9 2.4 white; circle 71.5 18.9 1.2 black; triangle 61.5 23.8 67 23.8 64.2 25.9 #c0504d; M 57 28 Q 61 30.1 64.2 25.9 Q 68 30.1 71 28 black; line 54 25.2 37 23.1 black; line 54 26.6 37 28.7 black; line 74 25.2 91 23.1 black; line 74 26.6 91 28.7 black"
# moon: full disc with two craters
sketch 740 120 120 120 "circle 50 50 44 #f4e19a; circle 36 40 8 #dcc77c; circle 62 62 6 #dcc77c"
When all of it is drawn, a new screenshot follows: look once, fix only what is clearly wrong, then done. You have drawn nothing yet: begin now."##;

/// Said once when a picture that is there already gets colours.
pub const COLOURING: &str = r##"COLOURING. The picture is there already, and parts of it are to get another colour for real. You have one more command for that, sketch, and it works here:
sketch x y w h "fill 50 60 red"   x y w h is a box close around the part that is meant, in pixels of the last screenshot. 50 60 is the place in that box to paint, on a grid from 0 0 (its top left) to 100 100 (its bottom right): well inside the part, and not on a line or on something that stands in it.
sketch x y w h "outline 50 60 red"   only the line around it
sketch x y w h "back light blue"   only for the background, which is all around the things in the picture
What the request names is a thing in the picture: "the window" is the one of the drawn house. All of a thing means each of its parts, in colours that suit them.
sketch chooses the fill tool and the colour by itself and checks what came of it: click none of them, and do not use draw, which only marks the screen. A colour is a name or #rrggbb.
One sketch line for each part, all of them in this one reply, without look. Never draw a shape once more to give it a colour, and change nothing else.
Example, for "make the roof red and the door blue":
sketch 300 120 240 90 "fill 50 60 red"
sketch 390 260 60 110 "fill 30 50 blue"
Then a new screenshot follows: look once, fix only what is clearly wrong, then done."##;

/// Said with it when the request names a thing that may not be there.
pub const OR_NEW: &str = "\nOnly when the thing is nowhere in the picture, draw it on free paper instead, as closed shapes with their colours on the same grid: sketch x y w h \"circle 50 50 40 yellow; rect 10 60 80 40 brown\"";

/// Said once when words are to be typed as they are shown.
pub const COPYING: &str = "TYPING. For this request there is one more command, on a line of its own:
copytype
It reads the words that are shown and types them quickly, also those that come later, until the test is over, and tells the result. It needs no field, no click before it and no ids; it also works where the page is only a picture. Never type the words yourself.
If the request names a length or a mode, click that first, then copytype in the same reply. If no test is on screen, open one first. Example:
click \"60\"
copytype";

/// How many plain shapes this asks for by their names: "a red square and two circles" is three.
pub fn plain_shapes(request: &str) -> usize {
    const SHAPES: &[&str] = &["rectangle", "square", "circle", "triangle", "oval", "ellipse", "star", "heart", "diamond", "pentagon", "hexagon", "octagon", "box", "ring", "polygon", "arrow", "dot", "disc", "disk"];
    let said = words(request);
    let words: Vec<&str> = said.split_whitespace().collect();
    let number = |w: &str| ["two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"].iter().position(|n| *n == w).map(|i| i + 2).or_else(|| w.parse().ok());
    words.iter().enumerate().map(|(i, w)| {
        let one = w.strip_suffix("es").filter(|o| SHAPES.contains(o)).or(w.strip_suffix('s').filter(|o| SHAPES.contains(o)));
        // "Three red circles": the number may stand before its colour.
        if one.is_some() { words[..i].iter().rev().take(3).find_map(|w| number(w)).unwrap_or(9).min(99) } else { usize::from(SHAPES.contains(w)) }
    }).sum()
}
#[test]
fn shapes_are_counted_by_their_names() {
    for (r, n) in [("draw a red rectangle", 1), ("Draw a red square and two blue circles", 3), ("draw a house with a red door", 0), ("draw boxes", 9), ("draw 3 big yellow stars.", 3), ("draw a cat", 0)] { assert_eq!(plain_shapes(r), n, "{r}"); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_picture_is_drawn_and_a_mark_is_put_on_top() {
        for r in ["draw a house in the paint app", "draw a house on this canvas", "draw a cat", "Draw a house with a sun and a tree.", "in the drawing app draw a car", "open paint and draw a flower", "paint a sunset over the sea",
            "can you sketch a boat for me", "make a drawing of my dog", "draw a red circle on the canvas", "please doodle something funny", "draw a smiley face", "draw a cat next to the house"] { assert!(draws(r, false), "{r}"); }
        for r in ["draw a red rectangle", "Draw two pencil strokes, then undo the second.", "Fill the blank canvas yellow.", "draw a line from the house to the tree", "draw a circle around the cat"] { assert!(draws(r, true), "{r}"); }
        for r in ["circle the button for me", "draw a red arrow pointing at Bold", "circle the total", "draw a box around the total", "draw a circle around the save button", "underline the title", "draw a circle", "highlight the price",
            "open paint", "start my old paint for me", "open my drawing", "what is a draw in chess", "draw a card", "draw up a contract", "open sketch and make a new page", "order paint and a brush", "Move Build contact form to Done.", "Add a card called Check links to To do.", "delete the drawing", "find a paint shop near me", "fill the form with my name"] { assert!(!draws(r, false), "{r}"); }
        for r in ["make the roof red", "Now fill the circle with yellow.", "Make the door of the house blue.", "Paint the roof red.", "Change the background to cyan.", "colour the sun orange and the sky light blue", "make the outline of the circle green", "color it in", "turn the car black"] { assert!(draws(r, true) && recolours(r), "{r}"); }
        for r in ["paint the house", "now paint it", "paint my house nicely", "Colour in the house please", "paint all the windows"] { assert!(paints_it(r) || recolours(r), "{r}"); }
        for r in ["add a smiley face to the circle", "give the cat a hat", "put a moon in the sky", "Now add two trees next to the house", "add some clouds", "add the sun"] { assert!(draws(r, true) && !draws(r, false) && !recolours(r), "{r}"); }
        for r in ["add a new page", "add a text saying hello", "put it in the folder", "add it to my notes", "add a layer", "give me a minute", "add this to the cart"] { assert!(!draws(r, true), "{r}"); }
        for r in ["draw a tree next to the house", "add a smiley face to the circle", "give the cat a hat", "put a cat on the roof"] { assert!(at_a_thing(r), "{r}"); }
        for r in ["draw a cat", "draw a yellow sun in the top right corner", "put a moon in the sky", "draw a house in the app", "draw a tree and a house"] { assert!(!at_a_thing(r), "{r}"); }
        for r in ["paint a house", "draw the house", "open paint", "add the sun", "paint the roof red", "paint me a cat"] { assert!(!paints_it(r), "{r}"); }
        for r in ["draw a red circle", "paint a red house", "add a blue door", "draw a yellow sun in the corner", "open the red file", "make a red square", "undo that", "save it", "select the red pen"] { assert!(!recolours(r), "{r}"); }
        for (r, all) in [("now color in the whole house", true), ("colour all of it in nice colours", true), ("make the roof red", false), ("fill the circle with yellow", false)] { assert_eq!(all_of_it(r), all, "{r}"); }
        for r in ["make the roof red", "change the background to dark"] { assert!(!draws(r, false), "{r}"); }
        assert!(!draws("draw an arrow at the pencil tool", true) && !draws("circle the pencil for me", true) && !draws("what does this app do", true));
        assert!(place("Google Chrome — Paint") && place("Quick sketchpad") && !place("Google Chrome — Inbox"));
    }
    #[test]
    fn a_place_to_draw_in_is_opened_first() {
        for r in ["Open and drawing app on web and draw something", "open a drawing app and draw a cat", "draw a tree online", "go to a sketch website and draw a car"] { assert!(draws(r, false) && opens(r), "{r}"); }
        for r in ["draw a tree", "draw an open door", "draw something funny"] { assert!(!opens(r), "{r}"); }
    }
    #[test]
    fn typing_what_is_shown() {
        for r in ["take the typing test", "do a 30 second typing test", "type what you see", "type the words shown on the screen", "type the text that is displayed", "test my typing speed"] { assert!(copies(r, false), "{r}"); }
        for r in ["type hello", "type a message to Sam", "type my name in the form", "write what you see in an email to Bob", "what is on the screen", "copy the text on the page", "reply with what you think", "do the 30 second test"] { assert!(!copies(r, false), "{r}"); }
        // The page says what kind of test it is.
        assert!(typing("Browser — Keys | A simple typing test") && typing("Browser — Typing games and races") && !typing("Browser — typing: support for type hints") && !typing("Browser — Inbox"));
        for r in ["do the 30 second test", "play a round", "take the test with 60 words"] { assert!(copies(r, true), "{r}"); }
        for r in ["type hello", "close this tab", "what is this page"] { assert!(!copies(r, true), "{r}"); }
    }
}
