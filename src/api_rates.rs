//! Paid, standard-tier USD per million tokens (input, cached input, output).
//! Price by provider AND model. The same model can cost different amounts on different hosts.
//! References and review date are in README.md.
use crate::model::Agent;
use chrono::{Datelike, Timelike};

fn openai_snapshot(model: &str) -> &str {
    if let Some((name, suffix)) = model
        .len()
        .checked_sub(11)
        .and_then(|i| model.split_at_checked(i))
        && suffix.starts_with('-')
        && chrono::NaiveDate::parse_from_str(&suffix[1..], "%Y-%m-%d").is_ok()
    {
        name
    } else {
        model
    }
}

pub(super) fn standard(
    agent: Agent,
    model: &str,
    prompt: u64,
    time: chrono::DateTime<chrono::Utc>,
) -> Option<(f64, f64, f64)> {
    let name = match agent {
        Agent::OpenAI => openai_snapshot(model),
        Agent::Gemini => model.strip_prefix("models/").unwrap_or(model),
        Agent::Fireworks => model
            .strip_prefix("accounts/fireworks/models/")
            .unwrap_or(model),
        _ => model,
    };
    let long = prompt > 272_000;
    Some(match (agent, name) {
        (Agent::OpenAI, "gpt-6.3-astra") => {
            if long {
                (16., 0.8, 60.)
            } else {
                (8., 0.4, 40.)
            }
        }
        (Agent::OpenAI, "gpt-6.2-sol") => {
            if long {
                (4., 0.2, 15.)
            } else {
                (2., 0.1, 10.)
            }
        }
        (Agent::OpenAI, "gpt-6.1-terra") => {
            if long {
                (2., 0.1, 7.5)
            } else {
                (1., 0.05, 5.)
            }
        }
        (Agent::OpenAI, "gpt-6-luna") => {
            if long {
                (0.2, 0.02, 0.75)
            } else {
                (0.1, 0.01, 0.5)
            }
        }
        (Agent::OpenAI, "gpt-5.5") => {
            if long {
                (10., 1., 45.)
            } else {
                (5., 0.5, 30.)
            }
        }
        (Agent::OpenAI, "gpt-5.4") => {
            if long {
                (5., 0.5, 22.5)
            } else {
                (2.5, 0.25, 15.)
            }
        }
        (Agent::OpenAI, "gpt-5.4-mini") => (0.75, 0.075, 4.5),
        (Agent::OpenAI, "gpt-5.4-nano") => (0.2, 0.02, 1.25),
        (Agent::OpenAI, "gpt-5.2") => (1.75, 0.175, 14.),
        (Agent::OpenAI, "gpt-5" | "gpt-5.1") => (1.25, 0.125, 10.),
        (Agent::OpenAI, "gpt-5-mini") => (0.25, 0.025, 2.),
        (Agent::OpenAI, "gpt-5-nano") => (0.05, 0.005, 0.4),
        (Agent::OpenAI, "gpt-4.1" | "o3") => (2., 0.5, 8.),
        (Agent::OpenAI, "gpt-4.1-mini") => (0.4, 0.1, 1.6),
        (Agent::OpenAI, "gpt-4.1-nano") => (0.1, 0.025, 0.4),
        (Agent::OpenAI, "gpt-4o") => (2.5, 1.25, 10.),
        (Agent::OpenAI, "gpt-4o-mini") => (0.15, 0.075, 0.6),
        (Agent::OpenAI, "o4-mini") => (1.1, 0.275, 4.4),
        (Agent::Gemini, "gemini-4-carbon") => (4., 0.20, 20.),
        (Agent::Gemini, "gemini-4-neon") => (3., 0.15, 15.),
        (Agent::Gemini, "gemini-3.8-flash") => {
            if time.year() < 2027 {
                (0.75, 0.075, 3.75)
            } else {
                (1.5, 0.15, 7.5)
            }
        }
        (Agent::Gemini, "gemini-3.5-flash-lite") => (0.3, 0.03, 2.5),
        (Agent::Gemini, "gemini-3.1-flash-lite") => (0.25, 0.025, 1.5),
        (Agent::Gemini, "gemini-3.1-pro-preview") => {
            if prompt > 200_000 {
                (4., 0.4, 18.)
            } else {
                (2., 0.2, 12.)
            }
        }
        (Agent::Xai, "grok-4.7") => (2., 0.5, 6.),
        (
            Agent::DeepSeek,
            "deepseek-flash"
            | "deepseek-v4-flash"
            | "deepseek-v4-flash-vision-exp"
            | "deepseek-v4-pro",
        ) => {
            // Published weekday UTC windows. Holiday exceptions can reduce the invoice.
            let peak =
                time.weekday().number_from_monday() <= 5 && matches!(time.hour(),1..=3|6..=9);
            match (name == "deepseek-v4-pro", peak) {
                (true, true) => (1.32, 0.044, 3.96),
                (true, false) => (0.66, 0.022, 1.98),
                (false, true) => (0.3, 0.006, 1.2),
                (false, false) => (0.15, 0.003, 0.6),
            }
        }
        (Agent::Mistral, "mistral-large-4-0" | "mistral-large-4" | "mistral-large") => {
            (0.7, 0.07, 2.1)
        }
        (Agent::Mistral, "mistral-small-2603" | "mistral-small-4" | "mistral-small-latest") => {
            (0.15, 0.15, 0.6)
        }
        (Agent::Mistral, "mistral-5-flash" | "mistral-5-0-flash") => (0.21, 0.025, 0.6),
        (Agent::Mistral, "mistral-5-nano") => (0.105, 0.0125, 0.3),
        (Agent::Groq, "openai/gpt-oss-120b") => (0.33, 0.165, 0.71),
        (Agent::Groq, "openai/gpt-oss-20b" | "openai/gpt-oss-safeguard-20b") => (0.17, 0.085, 0.36),
        (Agent::Together, "moonshotai/Kimi-K3") | (Agent::Fireworks, "kimi-k3") => (3., 0.3, 15.),
        (Agent::Together, "moonshotai/Kimi-K3.1-Pro")
        | (Agent::Fireworks, "kimi-k3p1-pro" | "kimi-k3-1-pro") => (2., 0.2, 10.),
        (
            Agent::Together,
            "deepseek-ai/DeepSeek-V4.1-Flash" | "deepseek-ai/DeepSeek-V4.1-Flash-1017",
        ) => (0.3, 0.006, 1.2),
        (Agent::Together, "deepseek-ai/DeepSeek-V4.1-Flash-1214") => (0.24, 0.0048, 0.96),
        (Agent::Together, "Qwen/Qwen3.5-9B") => (0.17, 0.17, 0.25),
        (Agent::Together, "zai-org/GLM-5.3-Flash") => (0.15, 0.03, 0.5),
        (Agent::Together, "zai-org/GLM-5.3") => (1.26, 0.234, 3.96),
        (Agent::Together, "zai-org/GLM-5.2") | (Agent::Fireworks, "glm-5p3") => (1.4, 0.26, 4.4),
        (Agent::Fireworks, "gpt-oss-120b") => (0.15, 0.015, 0.6),
        (Agent::Fireworks, "deepseek-v4p1-flash-1214") => (0.15, 0.003, 0.6),
        _ => return None,
    })
}
