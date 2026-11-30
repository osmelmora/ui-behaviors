use std::rc::Rc;

use rune::El;
use ui_behaviors::async_options::Status;

use crate::keys::Keys;

type RenderPart<S> = Rc<dyn Fn(&S) -> El>;
pub(crate) type ReadStatus<S> = Rc<dyn Fn(&S) -> Status>;

pub(crate) struct Messages<S> {
    pub(crate) empty: Option<RenderPart<S>>,
    pub(crate) status: Option<RenderPart<S>>,
}

impl<S> Default for Messages<S> {
    fn default() -> Self {
        Messages {
            empty: None,
            status: None,
        }
    }
}

impl<S> Clone for Messages<S> {
    fn clone(&self) -> Self {
        Messages {
            empty: self.empty.clone(),
            status: self.status.clone(),
        }
    }
}

impl<S> Messages<S> {
    pub(crate) fn in_the_list(&self, s: &S, keys: Keys, no_option: bool) -> Vec<El> {
        let empty = self.empty.as_ref().filter(|_| no_option);
        let empty = empty.map(|render| render(s).key(keys.part("empty")).role("status"));
        let status = self.status.as_ref();
        let status = status.map(|render| render(s).key(keys.part("status")).role("status"));
        empty.into_iter().chain(status).collect()
    }
}
