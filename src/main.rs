use async_openai::{Client, config::OpenAIConfig};
use clap::Parser;
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{BufWriter, Write},
    process::{self, Command},
};

#[derive(Parser)]
#[command(author, version, about)]
struct Args {
    #[arg(short = 'p', long)]
    prompt: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();

    let base_url = env::var("OPENROUTER_BASE_URL")
        .unwrap_or_else(|_| "https://openrouter.ai/api/v1".to_string());

    let api_key = env::var("OPENROUTER_API_KEY").unwrap_or_else(|_| {
        eprintln!("OPENROUTER_API_KEY is not set");
        process::exit(1);
    });

    let config = OpenAIConfig::new()
        .with_api_base(base_url)
        .with_api_key(api_key);

    let client = Client::with_config(config);

    let mut messages: Vec<Value> = Vec::new();
    messages.push(json!({
        "role": "user",
        "content": args.prompt,
    }));

    for _ in 0..10 {
        let response: Value = client
            .chat()
            .create_byot(json!({
                "messages": messages,
                "model": "anthropic/claude-haiku-4.5",
                "tools": [
                    {
                        "type": "function",
                        "function": {
                            "name": "Read",
                            "description": "Read and return contents of file",
                            "parameters": {
                                "type": "object",
                                "properties": {
                                    "file_path": {
                                        "type": "string",
                                        "description": "The path to the file to read."
                                    }
                                },
                                "required": ["file_path"],
                            }
                        }
                    },
                    {
                        "type": "function",
                        "function": {
                            "name": "Write",
                            "description": "Write content to a file",
                            "parameters": {
                                "type": "object",
                                "required": ["file_path", "content"],
                                "properties": {
                                    "file_path": {
                                        "type": "string",
                                        "description": "The path to the file to write to",
                                    },
                                    "content": {
                                        "type": "string",
                                        "description": "The content to write to the file",
                                    }
                                }
                            }
                        }
                    },
                    {
                        "type": "function",
                        "function": {
                            "name": "Bash",
                            "description": "Execute a shell command",
                            "parameters": {
                                "type": "Object",
                                "required": ["command"],
                                "properties": {
                                    "command": {
                                        "type": "string",
                                        "description": "The command to execute",
                                    }
                                }
                            }
                        }
                    }
                ]
            }))
            .await?;

        if let Some(tools) = response["choices"][0]["message"]["tool_calls"].as_array()
            && !tools.is_empty()
        {
            messages.push(response["choices"][0]["message"].clone());
            let tool_call = match &tools[0]["function"] {
                Value::Object(tool) => tool,
                _ => panic!("Invalid tool call"),
            };
            let tool_call_id = match &tools[0]["id"] {
                Value::String(id) => id,
                _ => panic!("Tool call id not provided or not string"),
            };
            let tool = match &tool_call["name"] {
                Value::String(name) => name,
                _ => panic!("Tool name must be a string"),
            };
            let args: Value = match &tool_call["arguments"] {
                Value::String(raw) => serde_json::from_str(raw.as_str()).unwrap(),
                _ => panic!("Invalid arguments"),
            };
            match tool.as_str() {
                "Read" => {
                    if let Value::String(path) = &args["file_path"] {
                        let content = fs::read_to_string(path).unwrap();
                        messages.push(json!({
                            "role": "tool",
                            "tool_call_id": tool_call_id,
                            "content": content,
                        }));
                    } else {
                        panic!("file_path must be a string")
                    }
                }
                "Write" => {
                    if let Some(file_path) = args["file_path"].as_str() {
                        if let Some(content) = args["content"].as_str() {
                            match fs::File::create(file_path) {
                                Ok(file) => {
                                    let mut writer = BufWriter::new(file);

                                    if let Err(err) = write!(writer, "{}", content) {
                                        eprintln!("An error occurred writing the file: {}", err);
                                    } else if let Err(err) = writer.flush() {
                                        eprintln!("An error occurred flushing the file: {}", err);
                                    } else {
                                        messages.push(json!({
                                            "role": "tool",
                                            "tool_call_id": tool_call_id,
                                            "content": "success"
                                        }));
                                    }
                                }
                                Err(err) => {
                                    eprintln!("An error occurred when opening the file: {}", err)
                                }
                            }
                        } else {
                            eprintln!("Missing arg `content`")
                        }
                    } else {
                        eprintln!("Missing arg `file_path`")
                    }
                }
                "Bash" => {
                    if let Some(command) = args["command"].as_str() {
                        let out = Command::new("sh").args(["-c", command]).output()?;

                        let stdout = String::from_utf8_lossy(&out.stdout);
                        let stderr = String::from_utf8_lossy(&out.stderr);
                        let content = format!("{}{}", stdout, stderr);

                        messages.push(json!({
                            "role": "tool",
                            "tool_call_id": tool_call_id,
                            "content": content,
                        }));
                    } else {
                        eprintln!("Missing arg `command`")
                    }
                }
                _ => panic!("Tool not implemented"),
            }
        } else {
            if let Some(content) = response["choices"][0]["message"]["content"].as_str() {
                println!("{}", content);
                break;
            }
        }
    }
    Ok(())
}
