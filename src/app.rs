use iced::widget::text_editor;
use iced::{Element, Length, Task};

pub struct App {
    content: text_editor::Content,
}

#[derive(Debug, Clone)]
pub enum Message {
    Edit(text_editor::Action),
}

impl App {
    pub fn new() -> (App, Task<Message>) {
        (
            App {
                content: text_editor::Content::new(),
            },
            Task::none(),
        )
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Edit(action) => self.content.perform(action),
        }
        Task::none()
    }

    pub fn view(&self) -> Element<'_, Message> {
        text_editor(&self.content)
            .height(Length::Fill)
            .on_action(Message::Edit)
            .into()
    }
}
