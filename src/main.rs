use async_openai::{Client, config::OpenAIConfig};
use clap::Parser;
use serde_json::{Value, json};
use std::{env, process, fs};
use std::process::Command;

#[derive(Parser)]
#[command(author, version, about)]
struct Args {
    #[arg(short = 'p', long)]
    prompt: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();

    // CodeCrafters sets OPENROUTER_API_KEY and OPENROUTER_BASE_URL when it runs your tests.
    // To run your program locally, set OPENROUTER_API_KEY to your own OpenRouter key.
    let base_url = env::var("OPENROUTER_BASE_URL")
        .unwrap_or_else(|_| "https://openrouter.ai/api/v1".to_string());

    // CodeCrafters sets OPENROUTER_MODEL to anthropic/claude-haiku-4.5 when it runs your tests. Locally, you can set it to any model.
    let model =
        env::var("OPENROUTER_MODEL").unwrap_or_else(|_| "anthropic/claude-haiku-4.5".to_string());

    let api_key = env::var("OPENROUTER_API_KEY").unwrap_or_else(|_| {
        eprintln!(
            "OPENROUTER_API_KEY is not set. CodeCrafters sets it when you run `codecrafters test` or `codecrafters submit`. To run your program directly, set it to your own OpenRouter key."
        );
        process::exit(1);
    });

    let config = OpenAIConfig::new()
        .with_api_base(base_url)
        .with_api_key(api_key);

    let client = Client::with_config(config);

    // You can use print statements as follows for debugging, they'll be visible when running tests.
    eprintln!("Logs from your program will appear here!");

    let mut messages = json!([{ "role": "user", "content": args.prompt }]);

    loop {
        let response: Value = client
        .chat()
        .create_byot(json!({
            "messages": messages,
            "model": model,
            "tools": [
                {
                    "type": "function",
                    "function": {
                        "name": "Read",
                        "description": "Read and return the contents of a file",
                        "parameters": {
                            "type": "object",
                            "properties": {
                                "file_path": {
                                    "type": "string",
                                    "description": "The path to the file to read"
                                }
                            },
                            "required": ["file_path"]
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
                            "description": "The path of the file to write to"
                          },
                          "content": {
                            "type": "string",
                            "description": "The content to write to the file"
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
                        "type": "object",
                        "required": ["command"],
                        "properties": {
                          "command": {
                            "type": "string",
                            "description": "The command to execute"
                          }
                        }
                      }
                    }
                  }
            ]
        }))
        .await?;

        let message = response["choices"][0]["message"].clone();
        messages.as_array_mut().unwrap().push(message);

        if response["choices"][0]["message"]["tool_calls"].is_null() || response["choices"][0]["message"]["tool_calls"].as_array().unwrap().is_empty() {
            let content = response["choices"][0]["message"]["content"].as_str().unwrap_or("");
            println!("{}", content);
            break;
        } else {
            let tool_calls = response["choices"][0]["message"]["tool_calls"].as_array().unwrap();
            for tool_call in tool_calls {
                let tool_name = tool_call["function"]["name"].as_str().unwrap();
                let args_str = tool_call["function"]["arguments"].as_str().unwrap();
                let tool_args: Value = serde_json::from_str(args_str).unwrap();
                let result = match tool_name {
                    "Read" => {
                        let file_path = tool_args["file_path"].as_str().unwrap();
                        fs::read_to_string(file_path).unwrap()
                    },
                    "Write" => {
                        let content = tool_args["content"].as_str().unwrap_or("");
                        let file_path = tool_args["file_path"].as_str().unwrap();
                        match fs::write(file_path, content) {
                            Ok(()) => format!("File written successfully: {}", file_path),
                            Err(e) => format!("Failed to write file: {}", e),
                        }
                    },
                    "Bash" => {
                        let command = tool_args["command"].as_str().unwrap();
                        let output = Command::new("bash").arg("-c").arg(command).output().unwrap();
                        let stdout = String::from_utf8(output.stdout).unwrap();
                        let stderr = String::from_utf8(output.stderr).unwrap();
                        format!("{stdout}{stderr}")

                    },
                    _ => format!("Invalid tool name: {}", tool_name),
                };
                messages.as_array_mut().unwrap().push(json!({
                    "role": "tool",
                    "tool_call_id": tool_call["id"],
                    "content": result
                }));
            }
        }
    }

    Ok(())
}
