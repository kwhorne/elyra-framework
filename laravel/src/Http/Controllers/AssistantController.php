<?php

namespace Elyra\Backend\Http\Controllers;

use Elyra\Backend\Events\AssistantUsed;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\RateLimiter;

/**
 * POST /elyra/assistant/v1/messages: the desktop's assistant reaches Claude
 * through here (RFC 0011), with the user's Sanctum token. The server's key is
 * added here and never leaves; what may be asked is capped first: the
 * models in config('elyra.assistant.models'), at most `max_tokens`, `per_minute`
 * requests per user, and no server tools unless allowed. A request with
 * `stream: true` is passed through as Claude writes it (RFC 0018), unless
 * `stream` is off. The tool loop stays on the desktop: its tools are the
 * desktop's commands.
 */
class AssistantController
{
    public function __invoke(Request $request)
    {
        $config = config('elyra.assistant');
        if (empty($config['key'])) {
            return $this->error(503, 'api_error', "The assistant isn't set up on the server.");
        }

        $user = $request->user();
        $allowed = RateLimiter::attempt(
            'elyra-assistant:'.$user->getAuthIdentifier(),
            (int) $config['per_minute'],
            fn () => true,
        );
        if (! $allowed) {
            return $this->error(429, 'rate_limit_error', 'Too many requests to the assistant; try again in a minute.');
        }

        // As it was sent, not as $request->json() has it: Laravel's middleware
        // trims strings and makes an empty one null there, and an array can't
        // tell {} from []. Claude refuses a conversation changed like that.
        $body = json_decode($request->getContent());
        if (! $body instanceof \stdClass) {
            return $this->error(422, 'invalid_request_error', "The request isn't a JSON object.");
        }
        $model = $body->model ?? null;
        if (! is_string($model) || ! in_array($model, $config['models'], true)) {
            return $this->error(422, 'invalid_request_error', 'The model `'.(is_string($model) ? $model : '').'` isn\'t allowed here.');
        }
        $stream = ! empty($body->stream);
        if ($stream && ! ($config['stream'] ?? true)) {
            return $this->error(422, 'invalid_request_error', "Streaming isn't proxied.");
        }
        // A server tool (web search, code execution) has a `type`; the
        // desktop's own tools don't. Code execution (the assistant's code
        // mode, RFC 0027) has a setting of its own.
        foreach ($body->tools ?? [] as $tool) {
            $type = $tool->type ?? 'custom';
            if ($type === 'custom' || $config['server_tools']) {
                continue;
            }
            if (str_starts_with((string) $type, 'code_execution_')) {
                if (! ($config['code_execution'] ?? false)) {
                    return $this->error(422, 'invalid_request_error', "Code execution isn't allowed here: the server sets ELYRA_ASSISTANT_CODE_EXECUTION=true to allow the assistant's code mode.");
                }
                continue;
            }
            if (str_starts_with((string) $type, 'web_search_')) {
                if (! ($config['web_search'] ?? false)) {
                    return $this->error(422, 'invalid_request_error', "Web search isn't allowed here: the server sets ELYRA_ASSISTANT_WEB_SEARCH=true to allow the assistant's web search.");
                }
                continue;
            }
            return $this->error(422, 'invalid_request_error', "Server tools aren't allowed here.");
        }
        $cap = (int) $config['max_tokens'];
        $body->max_tokens = min((int) ($body->max_tokens ?? $cap), $cap);
        $body = json_encode($body, JSON_THROW_ON_ERROR | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION);

        $upstream = Http::withHeaders([
            'x-api-key' => $config['key'],
            'anthropic-version' => $request->header('anthropic-version', '2026-10-21'),
        ])->timeout(120);
        $url = rtrim($config['url'], '/').'/v1/messages';

        if ($stream) {
            return $this->stream($upstream, $url, $body, $user, $model);
        }

        $response = $upstream->withBody($body, 'application/json')->post($url);

        if ($response->successful()) {
            $this->used($user, $model, (array) $response->json('usage', []));
        }

        return response($response->body(), $response->status())
            ->header('Content-Type', 'application/json');
    }

    /**
     * Pass Claude's stream through as it comes: the events unchanged, and the
     * usage read off them on the way for AssistantUsed. An error before the
     * stream starts is answered as it came.
     */
    private function stream($upstream, string $url, string $body, $user, string $model)
    {
        $response = $upstream->withOptions(['stream' => true])->withBody($body, 'application/json')->post($url);
        // An error, or an upstream that answered whole: as it came. A
        // streamed body reads once, so it's read once.
        if (! $response->successful() || ! str_starts_with((string) $response->header('Content-Type'), 'text/event-stream')) {
            $whole = $response->body();
            if ($response->successful()) {
                $this->used($user, $model, (array) (json_decode($whole, true)['usage'] ?? []));
            }

            return response($whole, $response->status())
                ->header('Content-Type', 'application/json');
        }

        return response()->stream(function () use ($response, $user, $model) {
            $source = $response->toPsrResponse()->getBody();
            $line = '';
            $usage = [];
            while (! $source->eof()) {
                $chunk = $source->read(1024);
                if ($chunk === '') {
                    continue;
                }
                echo $chunk;
                if (ob_get_level() > 0) {
                    ob_flush();
                }
                flush();
                // The usage, from the events as they pass.
                $line .= $chunk;
                while (($at = strpos($line, "\n")) !== false) {
                    $data = trim(substr($line, 0, $at));
                    $line = substr($line, $at + 1);
                    if (! str_starts_with($data, 'data:')) {
                        continue;
                    }
                    $event = json_decode(trim(substr($data, 5)), true);
                    if (($event['type'] ?? null) === 'message_start') {
                        $usage = (array) ($event['message']['usage'] ?? []);
                    } elseif (($event['type'] ?? null) === 'message_delta') {
                        $usage['output_tokens'] = $event['usage']['output_tokens'] ?? $usage['output_tokens'] ?? 0;
                    }
                }
            }
            $this->used($user, $model, $usage);
        }, 200, [
            'Content-Type' => 'text/event-stream',
            'Cache-Control' => 'no-cache',
            'X-Accel-Buffering' => 'no',
        ]);
    }

    /**
     * Tell what an answer used. Claude's input_tokens leaves out what was
     * read from the prompt cache or written to it: the prompt is all three.
     */
    private function used($user, string $model, array $usage): void
    {
        $read = (int) ($usage['cache_read_input_tokens'] ?? 0);
        $written = (int) ($usage['cache_creation_input_tokens'] ?? 0);
        event(new AssistantUsed(
            $user,
            $model,
            (int) ($usage['input_tokens'] ?? 0) + $read + $written,
            (int) ($usage['output_tokens'] ?? 0),
            $read,
            $written,
        ));
    }

    /** An error in the Messages API's shape, which the desktop reads. */
    private function error(int $status, string $type, string $message)
    {
        return response()->json([
            'type' => 'error',
            'error' => ['type' => $type, 'message' => $message],
        ], $status);
    }
}
