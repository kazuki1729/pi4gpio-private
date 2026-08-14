"""Request-shape tests for the native hardware PWM client API."""

import unittest

from pi4gpio_client.client import Pi4gpioClient


class RecordingClient(Pi4gpioClient):
    def __init__(self):
        super().__init__(socket_path="<unused>", auto_reconnect=False)
        self.requests = []

    def _request(self, bus, op_name, op_args=None, min_response_timeout=None):
        self.requests.append((bus, op_name, op_args, min_response_timeout))
        return {"ok": True}


class ClientPwmTest(unittest.TestCase):
    def test_pwm_apply_uses_integer_native_contract(self):
        client = RecordingClient()

        client.pwm_apply(12, 1_000, 250_000, polarity="normal", enabled=True)

        self.assertEqual(
            client.requests,
            [
                (
                    {"type": "pwm", "gpio": 12},
                    "pwm_apply",
                    {
                        "frequency_hz": 1_000,
                        "duty_ppm": 250_000,
                        "polarity": "normal",
                        "enabled": True,
                    },
                    None,
                )
            ],
        )

    def test_pwm_release_targets_the_same_gpio_route(self):
        client = RecordingClient()

        client.pwm_release(18)

        self.assertEqual(
            client.requests,
            [({"type": "pwm", "gpio": 18}, "release", None, None)],
        )


if __name__ == "__main__":
    unittest.main()
