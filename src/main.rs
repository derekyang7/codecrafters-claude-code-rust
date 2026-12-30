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

struct Skill {
    name: String,
    description: String,
    body: String,
    dir: String
}

fn get_skills() -> Vec<Skill> {
    let mut skills = Vec::new();
    let Ok(entries) = fs::read_dir(".claude/skills") else {
        return skills;
    };
    for entry in entries {
        let entry = entry.unwrap();
        if let Some(name) = entry.file_name().to_str() {
            if let Some(skill) = get_skill_by_name(name) {
                skills.push(skill);
            }
        }
    }
    skills
}

fn get_skill_by_name(name: &str) -> Option<Skill> {
    let text = fs::read_to_string(format!(".claude/skills/{name}/SKILL.md")).ok()?;
    let rest = text.strip_prefix("---\n")?;
    let (frontmatter, body) = rest.split_once("\n---")?;
    
    let mut skill_name = name.to_string();
    let mut description = String::new();

    for line in frontmatter.lines() {
        let (key, value) = line.split_once(": ").unwrap();
        match key {
            "name" => skill_name = value.to_string(),
            "description" => description = value.to_string(),
            _ => (),
        }
    }
    Some(Skill { name: skill_name, description, body: body.to_string(), dir: format!(".claude/skills/{name}") })
}

fn apply_arguments(body: &str, arguments: &[&str]) -> String {
    let mut result = body.trim().to_string();
    for (index, argument) in arguments.iter().enumerate() {
        result = result.replace(&format!("$ARGUMENTS[{index}]"), argument);
        result = result.replace(&format!("${index}"), argument);
    }
    result.replace("$ARGUMENTS", &arguments.join(" "))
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

    // Get available skills
    let skills = get_skills();
    let mut catalog = String::from("You have access to the following skills:\n");
    for skill in &skills {
        catalog.push_str(&format!("- {}: {}\n", skill.name, skill.description));
    }
    catalog.push_str("\nIf a skill matches the user's request, call the Skill tool with its name
and follow the instructions it returns.");

    // Parse user input for skills and arguments
    let tokens: Vec<&str> = args.prompt.split_whitespace().collect();
    let mut invoked = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        let Some(name) = tokens[index].strip_prefix("/") else {
            break;
        };
        if let Some(skill) = skills.iter().find(|skill| skill.name == name) {
            invoked.push(name);
            index += 1;
        } else {
            break;
        }
    }

    let arguments = &tokens[index..];

    let mut messages = json!([
        { "role": "system", "content": catalog }
    ]);

    if invoked.is_empty() {
        messages.as_array_mut().unwrap().push(json!({ "role": "user", "content": args.prompt }));
    } else {
        for name in invoked {
            let skill = skills.iter().find(|skill| skill.name == name).unwrap();
            let body = apply_arguments(&skill.body, arguments);
            let scripts_dir = format!("{}/scripts", skill.dir);
            let has_scripts = fs::read_dir(&scripts_dir)
            .map(|mut entries| entries.next().is_some())
            .unwrap_or(false);
            let content = if has_scripts {
                format!("Skill: {} (located at {})\nPaths in the instructions below are relative to that folder.\n\n{}", skill.name, skill.dir, body)
            } else {
                body
            };
            messages.as_array_mut().unwrap().push(json!({ "role": "user", "content": content }));
        }
    }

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
                  },
                  {
                    "type": "function",
                    "function": {
                      "name": "Skill",
                      "description": "Load a skill's instructions into the conversation",
                      "parameters": {
                        "type": "object",
                        "required": ["name"],
                        "properties": {
                          "name": { "type": "string", "description": "The name of the skill to use" },
                          "args": { "type": "string", "description": "Optional arguments for the skill" }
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
                    "Skill" => {
                        let name = tool_args["name"].as_str().unwrap();
                        let args = tool_args["args"].as_str().unwrap_or("");
                        let skill = skills.iter().find(|skill| skill.name == name).unwrap();
                        let body = apply_arguments(&skill.body, &[args]);
                        format!("Skill: {} (located at {})\n\n{}", skill.name, skill.dir, body)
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
