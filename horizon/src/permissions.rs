use crate::protocol::{Input, Message};
use anyhow::{bail, ensure, Result};

#[derive(Default, Debug, PartialEq, Eq, Clone, Copy)]
pub enum State {
    #[default]
    Idle,
    Connecting,
    PendingApproval,
    ViewOnly,
    ControlApproved,
    Paused,
    Disconnected,
    Error,
}

#[derive(Default)]
pub struct Gate {
    pub state: State,
    pub requested: bool,
    epoch: u64,
}
impl Gate {
    pub fn pending() -> Self {
        Self {
            state: State::PendingApproval,
            ..Self::default()
        }
    }
    pub fn view(&mut self) -> Result<Message> {
        ensure!(
            matches!(self.state, State::PendingApproval | State::Paused),
            "cannot approve viewing"
        );
        self.state = State::ViewOnly;
        Ok(Message::View)
    }
    pub fn request(&mut self) -> Result<()> {
        ensure!(
            self.state == State::ViewOnly && !self.requested,
            "invalid control request"
        );
        self.requested = true;
        Ok(())
    }
    pub fn grant(&mut self) -> Result<Message> {
        ensure!(
            self.state == State::ViewOnly && self.requested,
            "approval requires a request"
        );
        self.requested = false;
        self.epoch += 1;
        self.state = State::ControlApproved;
        Ok(Message::Grant { epoch: self.epoch })
    }
    pub fn revoke(&mut self, pause: bool) -> Result<Message> {
        if !self.streaming() {
            bail!("no active session")
        }
        self.requested = false;
        self.state = if pause {
            State::Paused
        } else {
            State::ViewOnly
        };
        Ok(if pause {
            Message::Pause
        } else {
            Message::Revoke
        })
    }
    pub fn streaming(&self) -> bool {
        matches!(self.state, State::ViewOnly | State::ControlApproved)
    }
    pub fn permits(&self, epoch: u64, input: &Input) -> bool {
        self.state == State::ControlApproved && epoch == self.epoch && input.valid()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fresh_local_approval_and_revocation() {
        let mut g = Gate::pending();
        let input = Input::Scroll(120);
        assert!(!g.streaming());
        assert!(g.grant().is_err());
        assert!(g.request().is_err());
        g.view().unwrap();
        assert!(g.grant().is_err());
        g.request().unwrap();
        g.grant().unwrap();
        assert!(g.permits(1, &input));
        g.revoke(true).unwrap();
        assert!(!g.permits(1, &input));
        g.view().unwrap();
        g.request().unwrap();
        g.grant().unwrap();
        assert!(!g.permits(1, &input));
        assert!(g.permits(2, &input));
        g.revoke(false).unwrap();
        assert!(!g.permits(2, &input));
        assert!(!Gate::pending().permits(2, &input));
    }
}
