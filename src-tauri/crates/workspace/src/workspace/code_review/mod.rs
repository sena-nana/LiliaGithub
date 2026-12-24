mod graphql;
mod mapping;
mod mutations;
mod reads;
mod seen;

pub use mutations::{
    github_create_pull_request_line_comment, github_reply_pull_request_review_thread,
    github_resolve_pull_request_review_thread, github_submit_pull_request_code_review,
};
pub use reads::{github_compare_commits, github_get_pull_request_code_review};
pub use seen::{review_get_seen, review_set_seen};

#[cfg(test)]
mod tests;
