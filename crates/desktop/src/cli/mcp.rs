use crate::{cli::desktop, ui::show, mcp, engine::session::Session};

pub(crate) fn command(demo: bool) {
    // Started by the agent of an engine that runs already: that one has the desktop.
    if mcp::join::relay() { return; }
    let mut session = Session::new(desktop(demo), demo);
    session.show = show::Show::start();
    mcp::serve(session)
}
