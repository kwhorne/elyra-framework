<?php

namespace Elyra\Backend\Notifications;

use Illuminate\Notifications\Notification;

/**
 * Someone mentioned the user in a comment (RFC 0092): kept for the
 * desktop's list and broadcast to it (RFC 0008), with a link to the record.
 */
class CommentMentioned extends Notification
{
    public function __construct(public array $comment, public string $title, public string $url) {}

    public function via(object $notifiable): array
    {
        return ['database', 'broadcast'];
    }

    public function toArray(object $notifiable): array
    {
        $who = $this->comment['author']['name'] ?? __('Someone');
        $body = preg_replace('/@\[([^\[\]\n]+)\]\(([^()\s]+)\)/', '@$1', $this->comment['body']);

        return [
            'title' => __(':name mentioned you on :title', ['name' => $who, 'title' => $this->title]),
            'body' => mb_strimwidth(strtok($body, "\n") ?: '', 0, 200, '…'),
            'url' => $this->url,
            'comment' => $this->comment['id'],
        ];
    }
}
