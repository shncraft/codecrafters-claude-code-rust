use serde::{Deserialize, Serialize};

use crate::{prompt::PromptMessage, response::ResponseMessage, tool::ToolMessage};

#[derive(Deserialize, Serialize, Debug)]
#[serde(untagged)]
pub enum Message {
    Prompt(PromptMessage),
    Tool(ToolMessage),
    Response(ResponseMessage),
}
